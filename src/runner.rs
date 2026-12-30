use crate::{
    config::{Config, Kind, Method, Status, Task, data_dir, game_day, is_open, save, stage_label},
    core::Core,
    log::{Level, Shopping, format_event},
    special::Recognition,
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

pub type Items = BTreeMap<String, String>;
pub enum Notice {
    Log(Level, String),
    Status(usize, Status),
    Preview(image::RgbaImage),
    Recognized(Box<Recognition>),
    DepotUpdated,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Queue,
    Screenshot,
    Recognize,
}

enum WaitFor<'a> {
    Connect,
    Screenshot,
    Recognize,
    Task(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StopState {
    Running,
    Watching,
    InCombat,
    Waiting(Instant),
    Stopping,
}

impl StopState {
    fn requested(self) -> bool {
        matches!(self, Self::Waiting(_) | Self::Stopping)
    }

    fn begin_task(&mut self, task: &Task) {
        if !self.requested() {
            *self = if task.kind == Kind::Roguelike && task.params["delay_abort"] == true {
                Self::Watching
            } else {
                Self::Running
            };
        }
    }

    fn event(&mut self, msg: i32, what: &Value) {
        *self = match (*self, msg, what.as_str()) {
            (Self::Watching, 20003, Some("StageInfo")) => Self::InCombat,
            (Self::InCombat, 20003, Some("RoguelikeCombatEnd")) => Self::Watching,
            (Self::Waiting(_), 20003, Some("RoguelikeCombatEnd")) => Self::Stopping,
            // A native task may finish without another combat callback.
            (Self::Waiting(_), 3, _) => Self::Stopping,
            (Self::InCombat | Self::Watching, 3, _) => Self::Running,
            _ => return,
        };
    }

    fn request(&mut self, now: Instant) {
        *self = if *self == Self::InCombat {
            Self::Waiting(now + Duration::from_secs(600))
        } else {
            Self::Stopping
        };
    }

    fn expired(self, now: Instant) -> bool {
        matches!(self, Self::Waiting(deadline) if now >= deadline)
    }
}

pub struct Run {
    pub operation: Operation,
    pub messages: Receiver<Notice>,
    cancel: Arc<Mutex<StopState>>,
    pub worker: thread::JoinHandle<Result<usize>>,
}
impl Run {
    pub fn begin(config: Config, items: Arc<Items>, operation: Operation) -> Self {
        let (tx, messages) = mpsc::channel();
        let cancel = Arc::new(Mutex::new(StopState::Running));
        let stop = cancel.clone();
        let worker = thread::spawn(move || {
            let core = Core::new(config.gpu)?;
            let mut runner = Runner {
                core,
                tx,
                stop,
                items,
                inventory: BTreeMap::new(),
                outcome: Status::Skipped,
            };
            runner.execute(&config, operation)
        });
        Self {
            operation,
            messages,
            cancel,
            worker,
        }
    }
    pub fn stop(&self) {
        self.cancel.lock().unwrap().request(Instant::now());
    }
    pub fn force_stop(&self) {
        *self.cancel.lock().unwrap() = StopState::Stopping;
    }
    pub fn waiting_for_combat(&self) -> bool {
        matches!(*self.cancel.lock().unwrap(), StopState::Waiting(_))
    }
    pub fn stopping(&self) -> bool {
        self.cancel.lock().unwrap().requested()
    }
}

struct Runner {
    core: Core,
    tx: Sender<Notice>,
    stop: Arc<Mutex<StopState>>,
    items: Arc<Items>,
    inventory: BTreeMap<String, i64>,
    outcome: Status,
}

fn due(last: NaiveDate, today: NaiveDate, interval: &str) -> bool {
    match interval {
        "每周" => last.iso_week() != today.iso_week(),
        "每天" => last != today,
        "每次" => true,
        _ => unreachable!(),
    }
}

pub(crate) fn target_fight(plan: &Value, held: i64, auto: bool) -> Option<Value> {
    let need = plan["count"].as_i64().unwrap() - held;
    (need > 0).then(|| {
        json!({
            "client_type":"Official", "stage":plan["stage"], "times":i32::MAX,
            "drops":{(plan["id"].as_str().unwrap()):need},
            "series": if auto {0} else {1}, "medicine":0,"stone":0
        })
    })
}

impl Runner {
    fn log(&self, level: Level, line: impl Into<String>) {
        let _ = self.tx.send(Notice::Log(level, line.into()));
    }
    fn cancelled(&self) -> bool {
        self.stop.lock().unwrap().requested()
    }

    fn execute(&mut self, cfg: &Config, operation: Operation) -> Result<usize> {
        self.log(
            Level::Good,
            format!(
                "MaaCore {}  ·  WebGPU {} 已就绪",
                self.core.version(),
                cfg.gpu
            ),
        );
        if self.cancelled() {
            return Ok(0);
        }
        self.log(
            Level::Info,
            format!(
                "连接 {}  ·  {}  ·  {}",
                Method(&cfg.settings.profile),
                cfg.address,
                Method(&cfg.settings.touch)
            ),
        );
        if cfg.settings.adb_lite && operation == Operation::Screenshot {
            self.log(Level::Detail, "ADB Lite 不支持原图直传，关闭后可重新测速");
        }
        self.core.connect(cfg)?;
        if !self.wait(WaitFor::Connect)? {
            return Ok(0);
        }
        match operation {
            Operation::Screenshot => {
                self.core.request_screenshot()?;
                if self.wait(WaitFor::Screenshot)? {
                    self.tx.send(Notice::Preview(self.core.screenshot()?))?;
                }
                return Ok(0);
            }
            Operation::Recognize => {
                if !self.cancelled() {
                    self.core
                        .append("Recruit", &cfg.settings.recruit_tool.params())?;
                    self.core.start()?;
                    self.wait(WaitFor::Recognize)?;
                }
                return Ok(0);
            }
            Operation::Queue => {}
        }
        let mut failures = 0;
        for (i, task) in cfg.enabled_tasks() {
            if self.cancelled() {
                break;
            }
            self.tx.send(Notice::Status(i, Status::Running))?;
            self.log(Level::Info, format!("第 {} 行  ·  {}", i + 1, task.title()));
            // A queue row can map to zero, one, or many native tasks.
            self.outcome = Status::Skipped;
            let result = self.task(task);
            let status = if result.is_err() {
                Status::Failed
            } else if self.cancelled() {
                Status::Stopped
            } else {
                self.outcome
            };
            self.tx.send(Notice::Status(i, status))?;
            result.with_context(|| task.title())?;
            failures += usize::from(status == Status::Failed);
        }
        Ok(failures)
    }

    fn task(&mut self, task: &Task) -> Result<()> {
        self.stop.lock().unwrap().begin_task(task);
        let p = &task.params;
        match task.kind {
            Kind::OperProgress if p["plans"].as_array().unwrap().is_empty() => {
                self.log(Level::Detail, "没有干员培养计划，跳过")
            }
            Kind::DepotMaintain => self.replenish(p)?,
            Kind::UserDataUpdate => {
                for (key, name, what) in
                    [("oper_box", "OperBox", "干员"), ("depot", "Depot", "仓库")]
                {
                    if p[key] != true || self.cancelled() {
                        continue;
                    }
                    let path = data_dir().join(format!("{name}.json"));
                    let interval = p["interval"].as_str().unwrap();
                    if interval != "每次" && path.try_exists()? {
                        let snapshot: Value = serde_json::from_slice(&fs::read(path)?)?;
                        let last = snapshot["day"].as_str().context("识别日期缺失")?.parse()?;
                        if !due(last, game_day(), interval) {
                            self.log(Level::Detail, format!("{what}已于 {last} 更新，跳过"));
                            continue;
                        }
                    }
                    self.native(name, &json!({}))?;
                }
            }
            _ => {
                if task.kind == Kind::Fight {
                    let stage = p["stage"].as_str().unwrap();
                    if !is_open(stage, game_day()) {
                        self.log(Level::Detail, format!("{stage} 今日未开放，跳过"));
                        return Ok(());
                    }
                    let desc = stage_label(stage);
                    self.log(Level::Info, format!("关卡  {desc}"));
                }
                self.native(&format!("{:?}", task.kind), &task.native_params())?;
            }
        }
        Ok(())
    }

    fn replenish(&mut self, params: &Value) -> Result<()> {
        // A live scan is required. A missing scan must never turn into a full refill.
        if !self.native("Depot", &json!({}))? {
            self.log(Level::Warn, "未取得本次库存，跳过库存保持");
            return Ok(());
        }
        for plan in params["plans"].as_array().unwrap() {
            if self.cancelled() {
                break;
            }
            let stage = plan["stage"].as_str().unwrap();
            let id = plan["id"].as_str().unwrap();
            let name = &self.items[id];
            let held = self.inventory.get(id).copied().unwrap_or(0);
            let status = format!("{name}  {held} / {}", plan["count"]);
            let Some(fight) = target_fight(plan, held, params["auto_series"] == true) else {
                self.log(Level::Detail, format!("{status}  已满足"));
                continue;
            };
            if !is_open(stage, game_day()) {
                self.log(Level::Detail, format!("{status}  {stage} 今日未开放"));
                continue;
            }
            self.log(
                Level::Info,
                format!("{status}  前往 {stage} 补充 {}", fight["drops"][id]),
            );
            self.native("Fight", &fight)?;
            if params["only_first"] == true {
                break;
            }
        }
        Ok(())
    }

    fn native(&mut self, name: &str, params: &Value) -> Result<bool> {
        if self.cancelled() {
            return Ok(false);
        }
        self.core.append(name, params)?;
        self.core.start()?;
        self.wait(WaitFor::Task(name))
    }

    // Connection ends on AsyncCallInfo. Each native task ends on AllTasksCompleted
    // followed by the core becoming idle, after its inter-task delay.
    fn wait(&mut self, kind: WaitFor<'_>) -> Result<bool> {
        let mut success = false;
        let mut skipped = false;
        let mut snapshot = None;
        let mut report = None;
        let recognizing = matches!(kind, WaitFor::Recognize);
        let mut shopping = Shopping::default();
        let mut announced = false;
        loop {
            // Never hold the UI's stop lock across a blocking MaaCore call.
            let state = *self.stop.lock().unwrap();
            if state == StopState::Stopping || state.expired(Instant::now()) {
                if matches!(state, StopState::Waiting(_)) {
                    *self.stop.lock().unwrap() = StopState::Stopping;
                    self.log(Level::Warn, "等待战斗结束已达 600 秒，立即停止肉鸽");
                }
                self.core.stop()?;
                return Ok(false);
            }
            if matches!(state, StopState::Waiting(_)) && !announced {
                self.log(
                    Level::Info,
                    "等待本场肉鸽战斗结束后停止，最长等待 10 分钟。再次点击可立即停止。",
                );
                announced = true;
            }
            let (msg, raw) = match self.core.events.recv_timeout(Duration::from_millis(60)) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(e) => return Err(e.into()),
            };
            let v: Value = serde_json::from_str(&raw)?;
            if matches!(msg, 20003 | 3) {
                self.stop.lock().unwrap().event(msg, &v["what"]);
            }
            if let Some((level, line)) = shopping.event(msg, &v) {
                self.log(level, line);
            } else if msg == 10002 && skipped {
                self.log(Level::Detail, "剿灭流程结束 · 已跳过");
            } else if let Some((level, line)) =
                format_event(msg, &v, recognizing.then_some("公招识别"))
            {
                self.log(level, line);
            }
            let d = &v["details"];
            if recognizing && msg == 20003 {
                Recognition::event(&mut report, v["what"].as_str().unwrap_or_default(), d)?;
            }
            match msg {
                0 | 1 => bail!("MaaCore 发生内部错误"),
                2 if v["what"] == "ResolutionChanged" => bail!("设备分辨率发生变化，请重新连接"),
                4 if matches!(kind, WaitFor::Connect) && v["what"] == "Connect" => {
                    ensure!(d["ret"] == true, "ADB 连接失败，请检查设备、地址和连接方式");
                    return Ok(true);
                }
                4 if matches!(kind, WaitFor::Screenshot) && v["what"] == "Screencap" => {
                    ensure!(d["ret"] == true, "MaaCore 截图失败");
                    self.log(Level::Good, format!("截图成功 · {} ms", d["cost"]));
                    return Ok(true);
                }
                10000 if !d["error"].is_null() => bail!("MaaCore 异常  {}", d["error"]),
                10002 => success = true,
                10004 => bail!("MaaCore 已停止本次任务"),
                20003 => match v["what"].as_str() {
                    Some("AnnihilationEntryNotFound") => skipped = true,
                    Some("DepotInfo") if d["done"] == true => {
                        let data: Value =
                            serde_json::from_str(d["data"].as_str().context("库存数据缺失")?)?;
                        ensure!(
                            data.as_object().is_some_and(|m| !m.is_empty()),
                            "仓库识别结果为空，已停止"
                        );
                        snapshot = Some(data);
                    }
                    Some("OperBoxInfo") if d["done"] == true => {
                        ensure!(
                            d["own_opers"].as_array().is_some_and(|a| !a.is_empty()),
                            "干员识别结果为空，已停止"
                        );
                        snapshot = Some(d.clone());
                    }
                    Some("StageDrops") => {
                        if let Some(drops) = d["drops"].as_array() {
                            add_drops(&mut self.inventory, drops);
                        }
                    }
                    _ => {}
                },
                3 if matches!(kind, WaitFor::Task(_) | WaitFor::Recognize) => break,
                _ => {}
            }
        }
        while self.core.running() {
            if self.cancelled() {
                self.core.stop()?;
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(20));
        }
        if recognizing {
            ensure!(
                success,
                "公招识别失败，请打开显示五个职业需求标签的界面后重试"
            );
            let result = report.context("未识别到完整的公招标签，请确认五个标签都在画面内")?;
            self.tx.send(Notice::Recognized(Box::new(result)))?;
        }
        if let WaitFor::Task(name @ ("Depot" | "OperBox")) = kind
            && success
        {
            let data = snapshot.context("识别结束但缺少完整数据，已停止")?;
            if name == "Depot" {
                self.inventory = serde_json::from_value(data.clone())?;
            }
            let path = data_dir().join(format!("{name}.json"));
            save(&path, &json!({"day":game_day().to_string(),"data":data}))?;
            if name == "Depot" {
                self.tx.send(Notice::DepotUpdated)?;
            }
        }
        if !skipped || !success {
            self.outcome = aggregate(self.outcome, success);
        }
        Ok(success)
    }
}

fn aggregate(previous: Status, success: bool) -> Status {
    if success && previous != Status::Failed {
        Status::Completed
    } else {
        Status::Failed
    }
}

fn add_drops(inventory: &mut BTreeMap<String, i64>, drops: &[Value]) {
    for drop in drops {
        if let (Some(id), Some(n)) = (drop["itemId"].as_str(), drop["quantity"].as_i64()) {
            *inventory.entry(id.to_owned()).or_default() += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_opted_in_roguelike_combat_delays_stop() {
        for (kind, enabled) in [
            (Kind::Fight, true),
            (Kind::Roguelike, false),
            (Kind::Roguelike, true),
        ] {
            let mut task = Task::new(kind);
            task.params["delay_abort"] = json!(enabled);
            let mut state = StopState::Running;
            state.begin_task(&task);
            state.event(20003, &json!("StageInfo"));
            state.request(Instant::now());
            assert!(state.requested());
            if kind == Kind::Roguelike && enabled {
                assert!(matches!(state, StopState::Waiting(_)));
                state.event(20003, &json!("RoguelikeCombatEnd"));
            }
            assert_eq!(state, StopState::Stopping);
        }
    }

    #[test]
    fn combat_wait_ends_on_timeout_second_click_or_task_completion() {
        let now = Instant::now();
        let mut between = StopState::InCombat;
        between.event(20003, &json!("RoguelikeCombatEnd"));
        between.request(now);
        assert_eq!(between, StopState::Stopping);

        let mut state = StopState::InCombat;
        state.request(now);
        assert!(!state.expired(now + Duration::from_secs(599)));
        assert!(state.expired(now + Duration::from_secs(600)));
        let mut finished = state;
        finished.event(3, &Value::Null);
        assert_eq!(finished, StopState::Stopping);
        state.request(now);
        assert_eq!(state, StopState::Stopping);
        state.event(20003, &json!("StageInfo"));
        assert_eq!(state, StopState::Stopping);
    }

    #[test]
    #[ignore = "compares native capture timings on the connected Android device, no inputs"]
    fn capture_costs() -> Result<()> {
        let mut cfg = Config::load(&crate::config::config_path())?;
        for lite in [true, false] {
            cfg.settings.adb_lite = lite;
            let core = Core::new(cfg.gpu)?;
            core.connect(&cfg)?;
            let wait = || -> Result<u64> {
                loop {
                    let (id, raw) = core.events.recv_timeout(Duration::from_secs(25))?;
                    let v: Value = serde_json::from_str(&raw)?;
                    if v["what"] == "FastestWayToScreencap" {
                        println!("ADB Lite {lite} · {}", v["details"]);
                    }
                    if id == 4 {
                        ensure!(v["details"]["ret"] == true, "{} 失败", v["what"]);
                        return Ok(v["details"]["cost"].as_u64().unwrap());
                    }
                }
            };
            wait()?;
            let mut samples = Vec::new();
            for _ in 0..8 {
                core.request_screenshot()?;
                samples.push(wait()?);
            }
            println!(
                "8 次截图 {samples:?} · 平均 {} ms",
                samples.iter().sum::<u64>() / 8
            );
            assert!(core.screenshot()?.pixels().any(|p| p[0] != 0));
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires Waydroid at the control center, opens the first assistant list without confirming"]
    fn waydroid_assistant_entry() -> Result<()> {
        let cfg = Config::load(&crate::config::config_path())?;
        let (tx, _messages) = mpsc::channel();
        let mut runner = Runner {
            core: Core::new(cfg.gpu)?,
            tx,
            stop: Arc::new(Mutex::new(StopState::Running)),
            items: Arc::new(Items::new()),
            inventory: BTreeMap::new(),
            outcome: Status::Skipped,
        };
        runner.core.connect(&cfg)?;
        assert!(runner.wait(WaitFor::Connect)?);
        for task in ["InfrastAssistantChangeTask", "InfrastAssistantChangeEntry1"] {
            assert!(
                runner.native("Custom", &json!({"task_names":[task]}))?,
                "{task}"
            );
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires Waydroid and reads a screenshot without input"]
    fn waydroid_screenshot() -> Result<()> {
        let mut config = Config::default();
        config.settings.profile = "Waydroid".to_owned();
        let run = Run::begin(config, Arc::new(Items::new()), Operation::Screenshot);
        let mut images = 0;
        for notice in run.messages {
            match notice {
                Notice::Log(_, line) => println!("{line}"),
                Notice::Preview(image) => {
                    println!("预览 {} × {}", image.width(), image.height());
                    assert!(image.pixels().any(|p| p[0] != 0));
                    images += 1;
                }
                _ => panic!("截图测试不能执行任务"),
            }
        }
        assert_eq!(run.worker.join().unwrap()?, 0);
        assert_eq!(images, 1);
        Ok(())
    }

    #[test]
    #[ignore = "requires Waydroid, no game actions enabled"]
    fn waydroid_queue_and_stop() -> Result<()> {
        let mut empty = Task::new(Kind::Award);
        empty.params = json!({"enable":false, "award":false});
        let mut cfg = Config::default();
        cfg.queue_mut().tasks = vec![empty; 2];
        cfg.queue_mut().selected = 0;
        for stop in [false, true] {
            let run = Run::begin(cfg.clone(), Arc::new(Items::new()), Operation::Queue);
            let mut statuses = vec![];
            let mut complete = 0;
            loop {
                match run.messages.recv_timeout(Duration::from_secs(30)) {
                    Ok(Notice::Preview(_) | Notice::DepotUpdated | Notice::Recognized(_)) => {
                        panic!("空任务不产生识别结果")
                    }
                    Ok(Notice::Status(i, status)) => statuses.push((i, status)),
                    Ok(Notice::Log(_, line)) => {
                        println!("{line}");
                        if line.contains("任务完成") {
                            complete += 1;
                        }
                        if stop && line.contains("任务开始") {
                            run.stop();
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(e) => return Err(e.into()),
                }
            }
            assert_eq!(run.worker.join().unwrap()?, 0);
            if stop {
                assert_eq!(statuses, [(0, Status::Running), (0, Status::Stopped)]);
            } else {
                assert_eq!(
                    statuses,
                    [
                        (0, Status::Running),
                        (0, Status::Completed),
                        (1, Status::Running),
                        (1, Status::Completed)
                    ]
                );
                assert_eq!(complete, 2);
            }
        }
        Ok(())
    }

    #[test]
    fn row_preserves_a_failed_subtask() {
        let mut status = aggregate(Status::Skipped, true);
        assert_eq!(status, Status::Completed);
        status = aggregate(status, false);
        assert_eq!(aggregate(status, true), Status::Failed);
    }

    #[test]
    fn paired_chip_drops_reduce_next_plan() {
        let mut inventory = BTreeMap::from([("3262".into(), 15), ("3232".into(), 19)]);
        let config = Config::default();
        let plans = &config.queue().tasks[7].params["plans"];
        let fight = target_fight(&plans[1], inventory["3262"], false).unwrap();
        assert_eq!(fight["drops"], json!({"3262":5}));
        assert_eq!(fight["stone"], 0);
        add_drops(&mut inventory, &[json!({"itemId":"3232","quantity":1})]);
        assert!(target_fight(&plans[2], inventory["3232"], false).is_none());
    }
    #[test]
    fn weekly_rollover() {
        let sunday = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert!(!due(sunday, sunday, "每周"));
        assert!(due(sunday, sunday.succ_opt().unwrap(), "每周"));
        assert!(is_open("CE-6", sunday));
        assert!(!is_open("CE-6", sunday.succ_opt().unwrap()));
    }
}
