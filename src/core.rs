use crate::config::{Config, config_dir, data_dir, runtime_dir};
use anyhow::{Context, Result, anyhow, ensure};
use libloading::Library;
use serde_json::Value;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    fs,
    path::Path,
    sync::{
        OnceLock,
        mpsc::{self, Receiver, Sender},
    },
};

// include/AsstCaller.h (MAA v6.23.5, Linux). The library and GPU sessions live
// until process exit. Only the worker owns a handle and calls through this API.
type Handle = *mut c_void;
type Str = *const c_char;
type Callback = unsafe extern "C" fn(i32, Str, *mut c_void);
type Action = unsafe extern "C" fn(Handle) -> u8;
type Event = (i32, String);
struct Api {
    _lib: Library,
    create: unsafe extern "C" fn(Callback, *mut c_void) -> Handle,
    destroy: unsafe extern "C" fn(Handle),
    option: unsafe extern "C" fn(Handle, i32, Str) -> u8,
    connect: unsafe extern "C" fn(Handle, Str, Str, Str, u8) -> i32,
    click: unsafe extern "C" fn(Handle, i32, i32, u8) -> i32,
    screencap: unsafe extern "C" fn(Handle, u8) -> i32,
    image: unsafe extern "C" fn(Handle, *mut c_void, u64) -> u64,
    append: unsafe extern "C" fn(Handle, Str, Str) -> i32,
    start: Action,
    stop: Action,
    running: Action,
    version: String,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn prepare_overrides(root: &Path) -> Result<()> {
    let resource = root.join("resource");
    let files: &[(&str, &[u8])] = &[
        ("tasks/trade.json", include_bytes!("../assets/trade.json")),
        (
            "tasks/recruit.json",
            include_bytes!("../assets/recruit.json"),
        ),
        (
            "tasks/mastery.json",
            include_bytes!("../assets/mastery.json"),
        ),
        (
            "tasks/material-synthesis.json",
            include_bytes!("../assets/material-synthesis.json"),
        ),
        (
            "tasks/mechanist.json",
            include_bytes!("../assets/mechanist.json"),
        ),
        (
            "tasks/assistant.json",
            include_bytes!("../assets/assistant.json"),
        ),
        (
            "tasks/blackflow.json",
            include_bytes!("../assets/blackflow.json"),
        ),
        (
            "template/SimpleMAAInventoryFull.png",
            include_bytes!("../assets/SimpleMAAInventoryFull.png"),
        ),
        (
            "tasks/blackflow-inventory.json",
            include_bytes!("../assets/blackflow-inventory.json"),
        ),
        (
            "tasks/blackflow-start.json",
            include_bytes!("../assets/blackflow-start.json"),
        ),
        (
            "tasks/blackflow-employ.json",
            include_bytes!("../assets/blackflow-employ.json"),
        ),
    ];
    for (name, contents) in files {
        let path = resource.join(name);
        if !path.try_exists()? {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, contents)?;
        }
    }
    Ok(())
}

impl Api {
    fn load(gpu: u32) -> Result<Self> {
        let dir = data_dir();
        fs::create_dir_all(&dir)?;
        let user = CString::new(dir.as_os_str().as_encoded_bytes())?;
        let runtime = runtime_dir();
        let overrides = config_dir();
        prepare_overrides(&overrides).context("初始化 SimpleMAA 资源覆盖配置失败")?;
        let device = CString::new(format!("webgpu:{gpu}"))?;
        let path = runtime.join("libMaaCore.so");
        // SAFETY: all symbol types follow AsstCaller.h and strings are alive for
        // the duration of each call. No other thread initializes global options.
        unsafe {
            let lib =
                Library::new(&path).with_context(|| format!("加载 {} 失败", path.display()))?;
            let set_dir = lib.get::<unsafe extern "C" fn(Str) -> u8>(b"AsstSetUserDir")?;
            let set_static =
                lib.get::<unsafe extern "C" fn(i32, Str) -> u8>(b"AsstSetStaticOption")?;
            let load = lib.get::<unsafe extern "C" fn(Str) -> u8>(b"AsstLoadResource")?;
            let version = lib.get::<unsafe extern "C" fn() -> Str>(b"AsstGetVersion")?;
            ensure!(set_dir(user.as_ptr()) != 0, "无法设置 MaaCore 数据目录");
            ensure!(set_static(2, device.as_ptr()) != 0, "无法启用 WebGPU {gpu}");
            // A second resource layer merges individual task fields with the official tasks.
            for root in [&runtime, &overrides] {
                let path = CString::new(root.as_os_str().as_encoded_bytes())?;
                ensure!(
                    load(path.as_ptr()) != 0,
                    "MaaCore 资源加载失败，请检查 {}",
                    root.join("resource").display()
                );
            }
            // v6.23.5 can return success after reverting a failed GPU session
            // to CPU. It reports the actual inference backends only in asst.log.
            let log = fs::read_to_string(dir.join("debug/asst.log"))?;
            let pid = format!("[Px{}]", std::process::id());
            let init = log
                .rsplit_once(&format!("set_static_option | key 2 value webgpu:{gpu}"))
                .context("未找到 MaaCore 本次推理初始化日志")?
                .1;
            let lines = init.lines().filter(|l| l.contains(&pid));
            ensure!(
                lines
                    .clone()
                    .any(|l| l.contains("WebGPU execution provider enabled"))
                    && lines
                        .clone()
                        .filter(|l| l.contains("FastDeploy WebGPU mode"))
                        .count()
                        >= 2
                    && !lines
                        .clone()
                        .any(|l| l.to_ascii_lowercase().contains("falling back to cpu")),
                "GPU 推理初始化未通过，已停止。详见 {}/debug/asst.log",
                dir.display()
            );
            Ok(Self {
                create: *lib.get(b"AsstCreateEx")?,
                destroy: *lib.get(b"AsstDestroy")?,
                option: *lib.get(b"AsstSetInstanceOption")?,
                connect: *lib.get(b"AsstAsyncConnect")?,
                click: *lib.get(b"AsstAsyncClick")?,
                screencap: *lib.get(b"AsstAsyncScreencap")?,
                image: *lib.get(b"AsstGetImage")?,
                append: *lib.get(b"AsstAppendTask")?,
                start: *lib.get(b"AsstStart")?,
                stop: *lib.get(b"AsstStop")?,
                running: *lib.get(b"AsstRunning")?,
                version: CStr::from_ptr(version()).to_str()?.to_owned(),
                _lib: lib,
            })
        }
    }
}

unsafe extern "C" fn callback(id: i32, json: Str, arg: *mut c_void) {
    // The sender stays boxed until AsstDestroy has joined all callback threads.
    let tx = unsafe { &*arg.cast::<Sender<Event>>() };
    let data = unsafe { CStr::from_ptr(json) }
        .to_string_lossy()
        .into_owned();
    let _ = tx.send((id, data));
}

pub struct Core {
    api: &'static Api,
    handle: Handle,
    _tx: Box<Sender<Event>>,
    pub events: Receiver<Event>,
}

impl Core {
    pub fn new(gpu: u32) -> Result<Self> {
        let api = API
            .get_or_init(|| Api::load(gpu).map_err(|e| format!("{e:#}")))
            .as_ref()
            .map_err(|e| anyhow!("{e}"))?;
        let (tx, events) = mpsc::channel();
        let tx = Box::new(tx);
        let arg = std::ptr::from_ref(&*tx).cast_mut().cast();
        let handle = unsafe { (api.create)(callback, arg) };
        ensure!(!handle.is_null(), "创建 MaaCore 实例失败");
        Ok(Self {
            api,
            handle,
            _tx: tx,
            events,
        })
    }
    pub fn version(&self) -> &str {
        &self.api.version
    }

    pub fn connect(&self, config: &Config) -> Result<()> {
        let settings = &config.settings;
        ensure!(
            settings.touch != "MaaFwAdb" || runtime_dir().join("libMaaControlUnit.so").is_file(),
            "当前 Linux 包缺少 MaaFw ADB 所需的 libMaaControlUnit.so，请另选触控方式"
        );
        let touch = CString::new(settings.touch.as_str())?;
        let lite = if settings.adb_lite { c"1" } else { c"0" };
        for (key, value) in [(2, touch.as_c_str()), (4, lite), (5, c"0")] {
            ensure!(
                unsafe { (self.api.option)(self.handle, key, value.as_ptr()) } != 0,
                "设置 MaaCore 选项 {key} 失败"
            );
        }
        // MaaCore substitutes both fields into its ADB command templates.
        ensure!(
            Path::new(&config.adb).is_file()
                && config
                    .adb
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-+".contains(&b)),
            "请填写有效的 ADB 文件路径，路径不可含空格或特殊符号"
        );
        ensure!(
            !config.address.is_empty()
                && !config.address.starts_with('-')
                && config
                    .address
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".:_-[]".contains(&b)),
            "请填写设备地址或 ADB 序列号"
        );
        let adb = CString::new(config.adb.as_str())?;
        let address = CString::new(config.address.as_str())?;
        let profile = CString::new(settings.profile.as_str())?;
        let call = unsafe {
            (self.api.connect)(
                self.handle,
                adb.as_ptr(),
                address.as_ptr(),
                profile.as_ptr(),
                0,
            )
        };
        ensure!(call > 0, "无法开始 ADB 连接");
        Ok(())
    }
    pub fn request_click(&self, x: i32, y: i32) -> Result<()> {
        ensure!(
            unsafe { (self.api.click)(self.handle, x, y, 0) } > 0,
            "MaaCore 未能提交点击"
        );
        Ok(())
    }
    pub fn request_screenshot(&self) -> Result<()> {
        ensure!(
            unsafe { (self.api.screencap)(self.handle, 0) } > 0,
            "MaaCore 未能开始截图"
        );
        Ok(())
    }
    pub fn screenshot(&self) -> Result<image::RgbaImage> {
        // AsstGetImage returns a PNG of the Core preview, or NullSize on error.
        let mut bytes = vec![0u8; 16 * 1024 * 1024];
        let len =
            unsafe { (self.api.image)(self.handle, bytes.as_mut_ptr().cast(), bytes.len() as u64) };
        ensure!(
            (1..=bytes.len() as u64).contains(&len),
            "未能读取 MaaCore 截图"
        );
        Ok(image::load_from_memory(&bytes[..len as usize])?.into_rgba8())
    }
    pub fn append(&self, kind: &str, params: &Value) -> Result<()> {
        let name = CString::new(kind)?;
        let data = CString::new(params.to_string())?;
        let id = unsafe { (self.api.append)(self.handle, name.as_ptr(), data.as_ptr()) };
        ensure!(id > 0, "MaaCore 拒绝了 {kind} 的参数，请检查关卡或任务配置");
        Ok(())
    }
    pub fn start(&self) -> Result<()> {
        ensure!(
            unsafe { (self.api.start)(self.handle) } != 0,
            "MaaCore 启动失败"
        );
        Ok(())
    }
    pub fn running(&self) -> bool {
        unsafe { (self.api.running)(self.handle) != 0 }
    }
    pub fn stop(&self) -> Result<()> {
        ensure!(
            unsafe { (self.api.stop)(self.handle) } != 0,
            "MaaCore 停止失败"
        );
        Ok(())
    }
}
impl Drop for Core {
    fn drop(&mut self) {
        unsafe { (self.api.destroy)(self.handle) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Kind::*;
    use serde_json::json;

    #[test]
    fn trade_override_only_changes_roi_and_preserves_user_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/trade.json");
        let config: Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(
            config,
            json!({"DroneAssistTrade":{"roi":[250,430,1000,120]}})
        );
        fs::write(&path, "{}")?;
        prepare_overrides(dir.path())?;
        assert_eq!(fs::read_to_string(path)?, "{}");
        Ok(())
    }

    #[test]
    fn recruit_only_waits_longer_after_confirming_a_slot() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/recruit.json");
        let config: Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(config, json!({"RecruitConfirm":{"postDelay":2000}}));
        fs::write(&path, "{}")?;
        prepare_overrides(dir.path())?;
        assert_eq!(fs::read_to_string(path)?, "{}");
        Ok(())
    }

    #[test]
    fn mastery_only_narrows_the_second_skill_click() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/mastery.json");
        let config: Value = serde_json::from_slice(&fs::read(path)?)?;
        assert_eq!(
            config,
            json!({"OperProgress@MasterySelectSkill2":{"rectMove":[36,32,21,21]}})
        );
        Ok(())
    }

    #[test]
    fn synthesis_checks_the_reward_popup_before_the_satisfied_label() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/material-synthesis.json");
        let config: Value = serde_json::from_slice(&fs::read(path)?)?;
        assert_eq!(
            config["MiniGame@MaterialSynthesis@Start"]["next"],
            json!([
                "MiniGame@MaterialSynthesis@Obtain",
                "MiniGame@MaterialSynthesis@Satisfied"
            ])
        );
        Ok(())
    }

    #[test]
    fn mechanist_inspection_leaves_existing_runs_untouched() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/mechanist.json");
        let tasks: Value = serde_json::from_slice(&fs::read(path)?)?;
        let entry = tasks["SimpleMAAMechanistCheck"]["next"].as_array().unwrap();
        for page in [
            "SimpleMAAMechanist@BlackFlow@Roguelike",
            "SimpleMAAMechanistEnter",
            "SimpleMAAMechanistOverview",
        ] {
            assert!(entry.contains(&json!(page)));
        }
        assert_eq!(
            tasks["SimpleMAAMechanist@BlackFlow@Roguelike@Begin"]["next"],
            json!(["SimpleMAAMechanistEnter"])
        );
        assert_eq!(
            tasks["SimpleMAAMechanistReturn"]["next"],
            json!(["SimpleMAAMechanistReady", "SimpleMAAMechanistSaved"])
        );
        assert!(tasks["SimpleMAAMechanistSaved"]["action"].is_null());
        assert!(tasks["SimpleMAAMechanistReady"]["action"].is_null());
        Ok(())
    }

    #[test]
    fn assistant_waits_for_report_only_on_entry() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let tasks = dir.path().join("resource/tasks");
        fs::create_dir_all(&tasks)?;
        fs::write(tasks.join("trade.json"), "{}")?;
        prepare_overrides(dir.path())?;
        let path = tasks.join("assistant.json");
        let config: Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(config.as_object().unwrap().len(), 2);
        let report = &config["SimpleMAAAssistantReport"];
        assert_eq!(
            config["InfrastAssistantEnter"]["next"],
            json!(["SimpleMAAAssistantReport"])
        );
        assert_eq!(report["algorithm"], "OcrDetect");
        assert_eq!(report["next"], json!(["InfrastAssistantFlag"]));
        assert_eq!(fs::read_to_string(tasks.join("trade.json"))?, "{}");
        fs::write(&path, "{}")?;
        prepare_overrides(dir.path())?;
        assert_eq!(fs::read_to_string(path)?, "{}");
        Ok(())
    }

    #[test]
    fn blackflow_drops_recognize_delayed_recruitment() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/blackflow.json");
        let config: Value = serde_json::from_slice(&fs::read(path)?)?;
        let next = config["BlackFlow@Roguelike@DropsFlag_default"]["next"]
            .as_array()
            .unwrap();
        for task in [
            "GetDrops#next",
            "Stages#next",
            "RecruitOther",
            "ChooseOperFlag",
        ] {
            assert!(next.contains(&json!(format!("BlackFlow@Roguelike@{task}"))));
        }
        Ok(())
    }

    #[test]
    fn blackflow_inventory_checks_share_only_the_warning_template() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let resource = dir.path().join("resource");
        let config: Value =
            serde_json::from_slice(&fs::read(resource.join("tasks/blackflow-inventory.json"))?)?;
        let template = "SimpleMAAInventoryFull.png";
        assert_eq!(
            config,
            json!({
                "BlackFlow@Roguelike@InventoryCleanupReady": {"template": template},
                "BlackFlow@Roguelike@InventoryFullFlag": {"template": template}
            })
        );
        let path = resource.join("template").join(template);
        let image = image::open(&path)?;
        assert_eq!((image.width(), image.height()), (104, 25));
        fs::write(&path, b"custom")?;
        prepare_overrides(dir.path())?;
        assert_eq!(fs::read(path)?, b"custom");
        Ok(())
    }

    #[test]
    fn blackflow_start_handles_late_collection_before_picking_roles() -> Result<()> {
        let dir = tempfile::tempdir()?;
        prepare_overrides(dir.path())?;
        let path = dir.path().join("resource/tasks/blackflow-start.json");
        let config: Value = serde_json::from_slice(&fs::read(path)?)?;
        let roles = "BlackFlow@Roguelike@RolesDefault";
        assert_eq!(
            config["BlackFlow@Roguelike@LastRewardNext"]["next"],
            json!([
                "BlackFlow@Roguelike@LastRewardNext@(BlackFlow@Roguelike@CloseCollection)",
                roles,
                "BlackFlow@Roguelike@LastReward-EnterPoint"
            ])
        );

        let begin = config["BlackFlow@Roguelike@Begin"]["next"]
            .as_array()
            .unwrap();
        let exit = begin
            .iter()
            .position(|task| task == "BlackFlow@Roguelike@ExitThenAbandon")
            .unwrap();
        assert!(begin[..exit].contains(&json!(roles)));
        assert!(begin[..exit].contains(&json!("BlackFlow@Roguelike@MissionFailedFlag2")));
        Ok(())
    }

    #[test]
    #[ignore = "loads the official runtime and prewarms GPU models without connecting"]
    fn offline_queue() -> Result<()> {
        let core = Core::new(0)?;
        println!("MaaCore {}", core.version());
        core.append("Custom", &json!({"task_names":["DroneAssistTrade"]}))?;
        core.append("Recruit", &crate::special::Options::default().params())?;
        for task in Config::default().queues.into_iter().flat_map(|q| q.tasks) {
            match task.kind {
                Spacer => continue,
                DepotMaintain => {
                    core.append("Depot", &json!({}))?;
                    for plan in task.params["plans"].as_array().unwrap() {
                        let fight = crate::runner::target_fight(plan, 0, false).unwrap();
                        core.append("Fight", &fight)?;
                    }
                }
                UserDataUpdate => core.append("OperBox", &json!({}))?,
                Mechanist => core.append("Roguelike", &task.native_params())?,
                OperProgress => core.append(
                    "OperProgress",
                    &json!({"plans":[{"name":"芬","skill_level":2},{"name":"陈","skill_mastery":[0,0,3]},
                        {"name":"阿米娅","role":"Caster","skill_mastery":[1,0,0]}]}),
                )?,
                _ => core.append(&format!("{:?}", task.kind), &task.native_params())?,
            }
        }
        for p in crate::rogue::presets() {
            core.append("Roguelike", &crate::rogue::native_params(&p))
                .with_context(|| format!("肉鸽 {} 模式 {}", p["theme"], p["mode"]))?;
        }
        for name in [
            "SimpleMAAMechanistCheck",
            "SimpleMAAMechanistEnter",
            "SimpleMAAMechanistReturn",
        ] {
            core.append("Custom", &json!({"task_names":[name]}))?;
        }
        let mut training = crate::mechanist::params();
        core.append(
            "Roguelike",
            &crate::mechanist::reset_params(&training).unwrap(),
        )?;
        training["opener"] = json!("机械师");
        for squad in crate::rogue::squads("BlackFlow") {
            training["squad"] = json!(squad);
            core.append("Roguelike", &crate::mechanist::native_params(&training))
                .with_context(|| format!("机械师带队 · {squad}"))?;
        }
        for goal in [
            "一技专三",
            "二技专三",
            "三技专三",
            "模组 1 级",
            "模组 2 级",
            "模组 3 级",
        ] {
            let mut p = crate::mechanist::params();
            p["goal"] = json!(goal);
            core.append("Roguelike", &crate::mechanist::native_params(&p))?;
        }
        for mode in [16, 32, 48, 0, 1] {
            let p = crate::reclamation::preset(mode);
            core.append("Reclamation", &crate::reclamation::native_params(&p))
                .with_context(|| format!("生息演算模式 {mode}"))?;
        }
        core.stop()?;
        assert!(!core.running());
        Ok(())
    }
}
