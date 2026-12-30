use crate::{App, Level, config::runtime_dir, runner::Items, update};
use anyhow::{Context, Result};
use iced::widget::image;
use serde_json::Value;
use std::{fs, sync::Arc};

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub profiles: Vec<String>,
    pub preview: Option<image::Handle>,
    pub installed: Option<update::Installed>,
    pub job: Option<update::Job>,
    pub progress: String,
    pub pending: bool,
}

impl App {
    pub fn load_runtime(&mut self) -> Result<()> {
        let root = runtime_dir();
        let Some(installation) = update::activate(&root)? else {
            self.settings.open = true;
            self.push(Level::Info, "首次使用，请先下载 MaaCore 和资源");
            return Ok(());
        };
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(
                root.join("resource").join(name),
            )?)?)
        };
        let profiles = read("config.json")?;
        self.settings.profiles = profiles["connection"]
            .as_array()
            .context("缺少连接配置")?
            .iter()
            .map(|p| p["configName"].as_str().unwrap().to_owned())
            .collect();
        let data = read("item_index.json")?;
        let items: Items = data
            .as_object()
            .context("缺少物品列表")?
            .iter()
            .map(|(k, v)| (k.clone(), v["name"].as_str().unwrap().to_owned()))
            .collect();
        self.roster = crate::rogue::Roster::load(&read("battle_data.json")?["chars"])?;
        self.depot.set_choices(&items);
        self.items = Arc::new(items);
        self.settings.installed = Some(installation);
        Ok(())
    }

    pub fn check_update(&mut self) {
        if self.settings.job.is_some() || self.settings.pending {
            return;
        }
        let current = self.settings.installed.as_ref().map(|i| i.version.clone());
        self.settings.progress = "正在检查 GitHub 稳定版…".into();
        self.push(Level::Detail, self.settings.progress.clone());
        self.settings.job = Some(update::Job::start(current));
    }

    pub fn poll_update(&mut self) -> bool {
        let Some(job) = &self.settings.job else {
            return false;
        };
        let finished = job.worker.is_finished();
        if let Some(note) = job.progress.try_iter().last() {
            self.settings.progress = note;
        }
        if !finished {
            return false;
        }
        let job = self.settings.job.take().unwrap();
        let (level, message) = match job.worker.join() {
            Ok(Ok(None)) => (Level::Good, "MaaCore 已是最新稳定版".to_owned()),
            Ok(Ok(Some(v))) if self.settings.installed.is_none() => match self.load_runtime() {
                Ok(()) => (Level::Good, format!("MaaCore v{v} 已安装")),
                Err(e) => (Level::Error, format!("安装失败 · {e:#}")),
            },
            Ok(Ok(Some(v))) => {
                self.settings.pending = true;
                (Level::Good, format!("已下载 v{v}，重启 SimpleMAA 后生效"))
            }
            Ok(Err(e)) => (Level::Error, format!("更新失败 · {e:#}")),
            Err(_) => (Level::Error, "更新线程异常退出".to_owned()),
        };
        self.settings.progress = message.clone();
        self.push(level, message);
        true
    }
}
