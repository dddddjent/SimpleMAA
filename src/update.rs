use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use semver::Version;
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

const LATEST: &str =
    "https://api.github.com/repos/MaaAssistantArknights/MaaAssistantArknights/releases/latest";

pub struct Installed {
    pub version: Version,
    // Other SimpleMAA windows must finish using this resource directory first.
    _lock: File,
}

fn version(dir: &Path) -> Result<Version> {
    Ok(Version::parse(
        fs::read_to_string(dir.join("version"))?.trim(),
    )?)
}

// Switch libraries and resources together, before any Core symbols are loaded.
pub fn activate(root: &Path) -> Result<Option<Installed>> {
    let next = root.with_extension("next");
    if next.try_exists()? {
        if root.try_exists()? {
            let guard = File::open(root)?;
            guard
                .try_lock()
                .context("请先关闭其他 SimpleMAA 窗口再应用更新")?;
            if version(&next)? > version(root)? {
                renameat_with(CWD, root, CWD, &next, RenameFlags::EXCHANGE)?;
            }
            fs::remove_dir_all(next)?;
        } else {
            fs::rename(next, root)?;
        }
    }
    if !root.try_exists()? {
        return Ok(None);
    }
    let lock = File::open(root)?;
    lock.lock_shared()?;
    Ok(Some(Installed {
        version: version(root)?,
        _lock: lock,
    }))
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

impl Release {
    fn linux_asset(&self) -> Result<(Version, &Asset)> {
        let v = Version::parse(
            self.tag_name
                .strip_prefix('v')
                .context("发布版本格式错误")?,
        )?;
        ensure!(v.pre.is_empty(), "不是稳定版");
        let name = format!("MAA-v{v}-linux-x86_64.tar.gz");
        let asset = self
            .assets
            .iter()
            .find(|a| a.name == name)
            .with_context(|| format!("GitHub 尚未发布 {name}"))?;
        ensure!(
            asset.browser_download_url.starts_with(
                "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/"
            ),
            "无效的发布地址"
        );
        Ok((v, asset))
    }
}

pub struct Job {
    pub progress: Receiver<String>,
    pub worker: thread::JoinHandle<Result<Option<Version>>>,
}

impl Job {
    pub fn start(current: Option<Version>) -> Self {
        let (tx, progress) = mpsc::channel();
        let worker =
            thread::spawn(move || check(&crate::config::runtime_dir(), current.as_ref(), &tx));
        Self { progress, worker }
    }
}

fn fetch(url: &str, mut write: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    let mut client = curl::easy::Easy::new();
    client.url(url)?;
    client.useragent("SimpleMAA")?;
    client.follow_location(true)?;
    client.fail_on_error(true)?;
    client.connect_timeout(Duration::from_secs(15))?;
    client.low_speed_limit(1024)?;
    client.low_speed_time(Duration::from_secs(30))?;
    let mut output = Ok(());
    let response = {
        let mut transfer = client.transfer();
        transfer.write_function(|bytes| {
            output = write(bytes);
            Ok(if output.is_ok() { bytes.len() } else { 0 })
        })?;
        transfer.perform()
    };
    output?;
    response?;
    Ok(())
}

fn check(root: &Path, current: Option<&Version>, tx: &Sender<String>) -> Result<Option<Version>> {
    let mut metadata = Vec::new();
    fetch(LATEST, |bytes| {
        metadata.extend_from_slice(bytes);
        Ok(())
    })?;
    let release: Release = serde_json::from_slice(&metadata)?;
    let (v, asset) = release.linux_asset()?;
    if current.is_some_and(|old| old >= &v) {
        return Ok(None);
    }
    tx.send(format!("正在下载 MaaCore v{v}"))?;
    fs::create_dir_all(root.parent().unwrap())?;
    let mut archive = tempfile::tempfile_in(root.parent().unwrap())?;
    let mut total = 0;
    let mut percent = 0;
    ensure!(asset.size > 0, "发布包为空");
    fetch(&asset.browser_download_url, |bytes| {
        archive.write_all(bytes)?;
        total += bytes.len() as u64;
        let progress = total * 100 / asset.size;
        if progress >= percent + 5 {
            percent = progress;
            tx.send(format!("下载 v{v}  ·  {percent}%"))?;
        }
        Ok(())
    })?;
    ensure!(total == asset.size, "下载未完成");
    tx.send(format!("解压 MaaCore v{v} 和资源"))?;
    archive.rewind()?;
    stage(root, &v, archive)?;
    Ok(Some(v))
}

fn stage(root: &Path, version: &Version, archive: impl Read) -> Result<()> {
    let tmp = tempfile::Builder::new()
        .prefix(".simplemaa-update-")
        .tempdir_in(root.parent().unwrap())?;
    let mut package = tar::Archive::new(GzDecoder::new(archive));
    for entry in package.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?;
        let path = path.strip_prefix(".").unwrap_or(&path);
        let library = path.components().count() == 1 && path.to_string_lossy().contains(".so");
        if library || path.starts_with("resource") {
            ensure!(entry.unpack_in(tmp.path())?, "发布包内路径无效");
        }
    }
    for name in [
        "libMaaCore.so",
        "resource/config.json",
        "resource/item_index.json",
        "resource/battle_data.json",
    ] {
        ensure!(tmp.path().join(name).is_file(), "发布包缺少 {name}");
    }
    fs::write(tmp.path().join("version"), version.to_string())?;
    fs::rename(tmp.path(), root.with_extension("next"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_waits_for_old_core() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("runtime");
        let next = root.with_extension("next");
        fs::create_dir(&next)?;
        fs::write(next.join("version"), "6.9.0")?;
        let running = activate(&root)?.unwrap();
        fs::create_dir(&next)?;
        fs::write(next.join("version"), "6.10.0")?;
        assert!(activate(&root).is_err());
        assert_eq!(version(&root)?, running.version);
        drop(running);
        assert_eq!(activate(&root)?.unwrap().version, Version::new(6, 10, 0));
        assert!(!next.exists());
        Ok(())
    }

    #[test]
    #[ignore = "downloads the official Linux package to a temporary directory"]
    fn github_install_and_recheck() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("runtime");
        let (tx, rx) = mpsc::channel();
        let v = check(&root, None, &tx)?.unwrap();
        for message in rx.try_iter() {
            println!("{message}");
        }
        assert!(!root.exists());
        let installed = activate(&root)?.unwrap();
        assert_eq!(installed.version, v);
        assert!(root.join("libMaaCore.so").is_file());
        assert!(check(&root, Some(&v), &tx)?.is_none());
        Ok(())
    }
}
