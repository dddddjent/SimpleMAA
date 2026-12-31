mod config;
mod core;
mod depot;
mod drag;
mod log;
mod mechanist;
mod options;
mod queues;
mod reclamation;
mod rogue;
mod runner;
mod settings;
mod special;
mod ui;
mod update;

use anyhow::{Context, Result, ensure};
use chrono::Local;
use config::{Config, Kind, Status, config_path, save};
use iced::{Font, Size, Subscription, Task, Theme, clipboard, time, widget::operation, window};
use log::Level;
use runner::{Items, Notice, Operation, Run};
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

const LOGO: &[u8] = include_bytes!("../assets/simplemaa.png");

fn main() -> iced::Result {
    let pixels = image::load_from_memory(LOGO).unwrap().into_rgba8();
    let (width, height) = pixels.dimensions();
    iced::application(App::new, App::update, App::view)
        .title(|app: &App| format!("SimpleMAA  ·  {}", app.page.name()))
        .default_font(Font::with_name("Noto Sans CJK SC"))
        .theme(|_: &App| {
            Theme::custom(
                "SimpleMAA",
                iced::theme::Palette {
                    background: ui::BASE,
                    primary: ui::BLUE,
                    text: ui::INK,
                    ..iced::theme::Palette::DARK
                },
            )
        })
        .window(window::Settings {
            icon: Some(window::icon::from_rgba(pixels.into_raw(), width, height).unwrap()),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "simplemaa".into(),
                ..Default::default()
            },
            size: Size::new(1160., 790.),
            min_size: Some(Size::new(990., 610.)),
            exit_on_close_request: false,
            ..Default::default()
        })
        .centered()
        .subscription(App::subscription)
        .run()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Queue,
    Special,
    Settings,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Self::Queue => "一键长草",
            Self::Special => "特殊任务",
            Self::Settings => "设置",
        }
    }
}

#[derive(Clone, Debug)]
enum Scope {
    Queue,
    Once,
    FromHere,
}

#[derive(Clone, Debug)]
enum Message {
    Navigate(Page),
    SelectTool(special::Tool),
    RecruitOptions(special::Options),
    Recognize,
    Profile(String),
    Address(String),
    AdbPath(String),
    Touch(String),
    AdbLite(bool),
    AutoUpdate(bool),
    CheckUpdate,
    TestConnection,
    ShowInventory(bool),
    ExpandPlan(Option<usize>),
    Plan(depot::Edit),
    Queue(queues::Action),
    Select(usize),
    Toggle(usize, bool),
    All(bool),
    Invert,
    Add(Kind),
    Shift(i32),
    Reorder { from: usize, to: usize },
    ScrollQueue(f32),
    Duplicate,
    Delete,
    Undo,
    Rename(String),
    Stage(Option<&'static str>),
    Param(&'static str, Value),
    TaskParams(Value),
    RosterSearch(&'static str, usize, String),
    Start(Scope),
    Stop,
    Tick,
    Follow(bool),
    Clear,
    Copy,
    Close,
}

struct Line {
    stamp: String,
    level: Level,
    body: String,
}

struct App {
    logo: iced::widget::image::Handle,
    config: Config,
    page: Page,
    special: special::Panel,
    settings: settings::Panel,
    depot: depot::Panel,
    roster: rogue::Roster,
    mechanist: Option<mechanist::Overview>,
    items: Arc<Items>,
    queue_dialog: Option<queues::Dialog>,
    logs: VecDeque<Line>,
    follow: bool,
    started: Instant,
    run: Option<Run>,
    closing: bool,
}

impl App {
    fn new() -> Self {
        let config =
            Config::load(&config_path()).expect("读取 ~/.config/simplemaa/config.json 失败");
        let mut app = Self::with_config(config, Items::new());
        app.reload_inventory();
        if let Err(e) = app.load_runtime() {
            app.page = Page::Settings;
            app.push(Level::Error, format!("加载 MaaCore 目录失败 · {e:#}"));
        } else if app.config.settings.auto_update {
            app.check_update();
        }
        app
    }

    fn with_config(config: Config, items: Items) -> Self {
        let mut app = Self {
            logo: iced::widget::image::Handle::from_bytes(LOGO),
            config,
            page: Page::Queue,
            special: special::Panel::default(),
            settings: settings::Panel::default(),
            depot: depot::Panel::default(),
            roster: rogue::Roster::default(),
            mechanist: None,
            items: Arc::new(items),
            queue_dialog: None,
            logs: VecDeque::new(),
            follow: true,
            started: Instant::now(),
            run: None,
            closing: false,
        };
        app.push(
            Level::Info,
            format!(
                "「{}」已载入 {} 项任务，勾选 {} 项",
                app.config.queue().name,
                app.config.task_count(),
                app.count()
            ),
        );
        app.push(
            Level::Detail,
            format!(
                "{}  ·  {}",
                config::Method(&app.config.settings.profile),
                app.config.address
            ),
        );
        app.push(
            Level::Detail,
            format!("启动任务时加载 MaaCore 和 WebGPU {}", app.config.gpu),
        );
        app
    }

    fn subscription(&self) -> Subscription<Message> {
        let close = window::close_requests().map(|_| Message::Close);
        let mut subscriptions = vec![close];
        if self.queue_dialog.is_some() {
            subscriptions.push(iced::event::listen_with(|event, _, _| {
                use iced::keyboard::{Event, Key, key::Named};
                matches!(
                    event,
                    iced::Event::Keyboard(Event::KeyPressed {
                        key: Key::Named(Named::Escape),
                        ..
                    })
                )
                .then_some(Message::Queue(queues::Action::Cancel))
            }));
        }
        if self.run.is_some() || self.settings.job.is_some() {
            subscriptions.push(time::every(Duration::from_millis(100)).map(|_| Message::Tick));
        }
        Subscription::batch(subscriptions)
    }

    fn count(&self) -> usize {
        self.config.enabled_tasks().count()
    }
    fn push(&mut self, level: Level, body: impl Into<String>) {
        if self.logs.len() == 1000 {
            self.logs.pop_front();
        }
        self.logs.push_back(Line {
            stamp: Local::now().format("%H:%M:%S").to_string(),
            level,
            body: body.into(),
        });
    }

    fn run_config(&self, scope: Scope) -> Config {
        let mut config = self.config.clone();
        for (i, t) in config.queue_mut().tasks.iter_mut().enumerate() {
            t.enabled = t.kind != Kind::Spacer
                && match scope {
                    Scope::Queue => t.enabled,
                    Scope::Once => i == self.config.queue().selected,
                    Scope::FromHere => i >= self.config.queue().selected && t.enabled,
                };
        }
        config
    }

    fn launch(&mut self, scope: Scope) -> Result<()> {
        let config = self.run_config(scope);
        let n = config.enabled_tasks().count();
        ensure!(n > 0, "所选范围内没有勾选的任务");
        for (i, task) in config.enabled_tasks() {
            task.validate()
                .with_context(|| format!("第 {} 行 · {}", i + 1, task.title()))?;
            let p = &task.params;
            let check = |id: &Value| -> Result<()> {
                ensure!(
                    self.items.contains_key(id.as_str().unwrap()),
                    "第 {} 行 · 请重新选择物品",
                    i + 1
                );
                Ok(())
            };
            match task.kind {
                Kind::Mechanist if p["goal"] == "检查" => {}
                Kind::Roguelike | Kind::Mechanist => self
                    .roster
                    .validate(&task.native_params())
                    .with_context(|| format!("第 {} 行 · 开局干员", i + 1))?,
                Kind::Fight if p["drop_id"] != "" => check(&p["drop_id"])?,
                Kind::DepotMaintain => {
                    for plan in p["plans"].as_array().unwrap() {
                        check(&plan["id"])?;
                    }
                }
                _ => {}
            }
        }
        save(&config_path(), &self.config)?;
        for task in &mut self.config.queue_mut().tasks {
            task.status = Status::Idle;
        }
        self.push(
            Level::Info,
            format!(
                "「{}」开始执行 {n} 项任务，正在加载核心…",
                config.queue().name
            ),
        );
        self.started = Instant::now();
        self.run = Some(Run::begin(config, self.items.clone(), Operation::Queue));
        Ok(())
    }

    fn poll(&mut self) -> bool {
        let Some(run) = &self.run else {
            return false;
        };
        let recognizing = run.operation == Operation::Recognize;
        let finished = run.worker.is_finished();
        let messages: Vec<_> = run.messages.try_iter().collect();
        let changed = finished || !messages.is_empty();
        for msg in messages {
            match msg {
                Notice::Status(i, status) => self.config.queue_mut().tasks[i].status = status,
                Notice::Log(l, s) => {
                    if recognizing {
                        self.special.status.clone_from(&s);
                    }
                    self.push(l, s);
                }
                Notice::Recognized(report) => self.special.result = Some(report),
                Notice::DepotUpdated => self.reload_inventory(),
                Notice::Mechanist(info) => self.mechanist = Some(info),
                Notice::Preview(img) => {
                    let (w, h) = img.dimensions();
                    self.settings.preview =
                        Some(iced::widget::image::Handle::from_rgba(w, h, img.into_raw()));
                }
            }
        }
        if finished {
            let run = self.run.take().unwrap();
            let stopped = run.stopping();
            let outcome = run.worker.join();
            if recognizing {
                self.special.error = !matches!(outcome, Ok(Ok(_)));
                self.special.status = match &outcome {
                    Err(_) => "公招识别线程异常退出".into(),
                    Ok(Err(e)) => format!("{e:#}"),
                    Ok(Ok(_)) if stopped => "已停止识别，请检查游戏中已选的标签和时长".into(),
                    Ok(Ok(_)) => format!("{}  识别完成", Local::now().format("%H:%M:%S")),
                };
                if stopped || self.special.error {
                    self.special.result = None;
                }
            }
            match outcome {
                Err(_) => {
                    for task in &mut self.config.queue_mut().tasks {
                        if task.status == Status::Running {
                            task.status = Status::Failed;
                        }
                    }
                    self.push(Level::Error, "执行线程异常退出");
                }
                Ok(Err(e)) => self.push(Level::Error, format!("{e:#}")),
                Ok(Ok(_)) if stopped => self.push(Level::Warn, "操作已停止"),
                Ok(Ok(_)) if run.operation == Operation::Screenshot => {
                    self.push(Level::Good, "连接测试完成")
                }
                Ok(Ok(_)) if recognizing => self.push(Level::Good, "公招识别完成，等待手动确认"),
                Ok(Ok(_))
                    if self
                        .config
                        .queue()
                        .tasks
                        .iter()
                        .any(|t| t.status == Status::Review) =>
                {
                    self.push(Level::Warn, "队列停在机械师培养，请在特勤培训中确认进度");
                }
                Ok(Ok(0)) => self.push(Level::Good, "任务队列执行完毕"),
                Ok(Ok(n)) => self.push(Level::Warn, format!("队列结束，有 {n} 项执行失败")),
            }
        }
        changed
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        use Message::*;
        match message {
            Close => {
                if let Some(run) = &self.run {
                    run.force_stop();
                    self.closing = true;
                    self.push(Level::Warn, "正在停止任务并退出…");
                } else {
                    return iced::exit();
                }
            }
            Tick => {
                let changed = self.poll() | self.poll_update();
                if self.closing && self.run.is_none() {
                    return iced::exit();
                }
                if !changed {
                    return Task::none();
                }
            }
            _ if self.queue_dialog.is_some() && !matches!(message, Queue(_)) => {
                return Task::none();
            }
            Copy => {
                return clipboard::write(
                    self.logs
                        .iter()
                        .map(|l| format!("{}  {}", l.stamp, l.body))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            Clear => self.logs.clear(),
            Follow(on) => self.follow = on,
            Navigate(page) => {
                self.page = page;
                if self.follow && page != Page::Special {
                    return operation::snap_to_end("log");
                }
                return Task::none();
            }
            SelectTool(tool) => {
                self.special.tool = tool;
                return Task::none();
            }
            ShowInventory(show) => {
                self.depot.show_all = show;
                return operation::snap_to("options", operation::RelativeOffset::START);
            }
            ExpandPlan(index) => {
                self.depot.expanded = index;
                return Task::none();
            }
            CheckUpdate => self.check_update(),
            AutoUpdate(on) => {
                self.config.settings.auto_update = on;
                self.save_config();
            }
            Stop => {
                if let Some(run) = &self.run {
                    if run.waiting_for_combat() {
                        run.force_stop();
                    } else {
                        run.stop();
                    }
                    self.push(Level::Warn, "正在停止，等待 MaaCore 退出当前操作…");
                }
            }
            Select(i) => {
                self.config.queue_mut().selected = i;
                self.depot.expanded = None;
                self.depot.show_all = false;
                self.save_config();
                return operation::snap_to("options", operation::RelativeOffset::START);
            }
            _ if self.run.is_some() => return Task::none(),
            RosterSearch(key, index, query) => {
                self.roster.search(key, index, query);
                return Task::none();
            }
            Queue(action) => return self.manage_queue(action),
            ScrollQueue(y) => {
                return operation::scroll_to("queue", operation::AbsoluteOffset { x: 0., y });
            }
            Start(_) | TestConnection | Recognize if self.settings.installed.is_none() => {
                self.push(Level::Warn, "请先在设置中安装 MaaCore");
            }
            Recognize => {
                if self.page != Page::Special || self.special.tool != special::Tool::Recruit {
                    return Task::none();
                }
                if let Err(e) = self.special.begin() {
                    self.push(Level::Warn, format!("{e:#}"));
                }
                self.push(Level::Info, "开始公招识别，等待连接…");
                self.started = Instant::now();
                self.run = Some(Run::begin(
                    self.config.clone(),
                    self.items.clone(),
                    Operation::Recognize,
                ));
            }
            RecruitOptions(options) => {
                self.config.settings.recruit_tool = options;
                self.save_config();
                return Task::none();
            }
            TestConnection => {
                self.settings.preview = None;
                self.push(Level::Info, "正在测试连接并获取截图…");
                self.started = Instant::now();
                self.run = Some(Run::begin(
                    self.config.clone(),
                    self.items.clone(),
                    Operation::Screenshot,
                ));
            }
            Start(scope) => {
                if let Err(e) = self.launch(scope) {
                    self.push(Level::Error, format!("{e:#}"))
                }
            }
            edit => {
                let changed_task =
                    matches!(edit, Reorder { from, .. } if from != self.config.queue().selected);
                self.edit(edit);
                self.save_config();
                if changed_task {
                    return operation::snap_to("options", operation::RelativeOffset::START);
                }
                return Task::none();
            }
        }
        if self.follow {
            operation::snap_to_end("log")
        } else {
            Task::none()
        }
    }

    fn save_config(&mut self) {
        if let Err(e) = save(&config_path(), &self.config) {
            self.push(Level::Error, format!("配置保存失败  {e:#}"));
        }
    }

    fn edit(&mut self, edit: Message) {
        use Message::*;
        let queue = self.config.queue_mut();
        let tasks = &mut queue.tasks;
        let i = queue.selected;
        if matches!(
            edit,
            Profile(_) | Address(_) | AdbPath(_) | Touch(_) | AdbLite(_)
        ) {
            self.settings.preview = None;
        }
        if matches!(edit, Add(_) | Duplicate | Delete | Undo)
            || matches!(edit, Reorder { from, .. } if from != i)
        {
            self.depot.expanded = None;
            self.depot.show_all = false;
        }
        match edit {
            Plan(change) => {
                self.depot.edit(&mut tasks[i].params, change);
                tasks[i].status = Status::Idle;
            }
            Profile(v) => self.config.settings.profile = v,
            Address(v) => self.config.address = v,
            AdbPath(v) => self.config.adb = v,
            Touch(v) => self.config.settings.touch = v,
            AdbLite(v) => self.config.settings.adb_lite = v,
            Toggle(i, v) => {
                tasks[i].enabled = tasks[i].kind != Kind::Spacer && v;
                tasks[i].status = Status::Idle;
            }
            All(v) => tasks.iter_mut().for_each(|t| {
                t.enabled = t.kind != Kind::Spacer && v;
                t.status = Status::Idle;
            }),
            Invert => tasks.iter_mut().for_each(|t| {
                t.enabled = t.kind != Kind::Spacer && !t.enabled;
                t.status = Status::Idle;
            }),
            Rename(name) => tasks[i].name = name,
            Stage(stage) => {
                let task = &mut tasks[i];
                task.params["custom_stage"] = Value::Bool(stage.is_none());
                task.params["stage"] = Value::from(stage.unwrap_or_default());
                task.status = Status::Idle;
            }
            TaskParams(params) => {
                tasks[i].params = params;
                tasks[i].status = Status::Idle;
            }
            Param(key, value) => {
                if key == "drop_id" && value == "" {
                    tasks[i].params["drop_count"] = serde_json::json!(0);
                }
                tasks[i].params[key] = value;
                tasks[i].status = Status::Idle;
            }
            Add(kind) => {
                if kind == Kind::StartUp
                    && queue
                        .deleted
                        .as_ref()
                        .is_some_and(|(_, t)| t.kind == Kind::StartUp)
                {
                    queue.deleted = None;
                }
                let index = (i + 1).min(tasks.len());
                tasks.insert(index, config::Task::new(kind));
                queue.selected = index;
            }
            Shift(step) => {
                let j = i.saturating_add_signed(step as isize);
                if j < tasks.len() {
                    tasks.swap(i, j);
                    queue.selected = j;
                }
            }
            Reorder { from, to } => {
                let task = tasks.remove(from);
                tasks.insert(to, task);
                queue.selected = to;
            }
            Duplicate => {
                let mut copy = tasks[i].clone();
                copy.status = Status::Idle;
                if copy.kind != Kind::Spacer {
                    copy.name = format!("{} 副本", copy.title());
                }
                copy.enabled = false;
                tasks.insert(i + 1, copy);
                queue.selected += 1;
            }
            Delete => {
                queue.deleted = Some((i, tasks.remove(i)));
                queue.selected = i.min(tasks.len().saturating_sub(1));
            }
            Undo => {
                if let Some((index, task)) = queue.deleted.take() {
                    queue.selected = index.min(tasks.len());
                    tasks.insert(queue.selected, task);
                }
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Message::*;
    use serde_json::json;

    #[test]
    fn queue_scopes_and_edits() {
        let mut app = App::with_config(Config::default(), Items::new());
        assert_eq!(app.config.queue().tasks.len(), 17);
        assert_eq!(app.count(), 12);
        for index in 0..app.config.queue().tasks.len() {
            app.config.queue_mut().selected = index;
            let _ = app.view();
            app.config.queue().tasks[index].validate().unwrap();
        }
        app.config.queue_mut().selected = 4;
        let enabled = |cfg: Config| {
            cfg.queue()
                .tasks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.enabled.then_some(i))
                .collect::<Vec<_>>()
        };
        assert_eq!(enabled(app.run_config(Scope::Once)), [4]);
        assert_eq!(
            enabled(app.run_config(Scope::FromHere)),
            [6, 7, 8, 9, 10, 12, 13, 14, 15]
        );
        assert!(!app.config.queue().tasks[4].enabled);
        app.edit(Duplicate);
        app.edit(Param("stage", json!("1-7")));
        app.edit(Shift(-1));
        assert_eq!(app.config.queue().tasks[4].params["stage"], "1-7");
        assert_eq!(app.config.queue().tasks[5].params["stage"], "PR-D-2");
        app.edit(Delete);
        app.edit(Undo);
        assert_eq!(app.config.queue().tasks[4].params["stage"], "1-7");
        app.edit(Invert);
        assert_eq!(app.count(), 3);
    }

    #[test]
    fn dragging_keeps_task_settings_selection_and_status() {
        let mut app = App::with_config(Config::default(), Items::new());
        app.config.queue_mut().tasks[4].status = Status::Completed;
        app.edit(Reorder { from: 4, to: 1 });
        assert_eq!(app.config.queue().selected, 1);
        let moved = &app.config.queue().tasks[1];
        assert_eq!(moved.params["stage"], "PR-D-2");
        assert_eq!(moved.status, Status::Completed);
        assert!(!moved.enabled);
        assert_eq!(app.config.queue().tasks[2].kind, Kind::Infrast);
        app.edit(Reorder { from: 3, to: 16 });
        assert_eq!(app.config.queue().selected, 16);
        assert_eq!(app.config.queue().tasks[16].kind, Kind::Spacer);
        assert_eq!(app.config.queue().tasks[3].params["stage"], "Annihilation");
        assert_eq!(app.count(), 12);
    }

    #[test]
    fn spacer_cannot_run() {
        let mut app = App::with_config(Config::default(), Items::new());
        app.config.queue_mut().selected = 2;
        assert_eq!(app.config.task_count(), 14);
        app.edit(All(true));
        assert_eq!(app.count(), 14);
        assert_eq!(app.run_config(Scope::Once).enabled_tasks().count(), 0);
        app.edit(Invert);
        assert_eq!(app.count(), 0);
        app.edit(Duplicate);
        app.edit(Shift(-1));
        assert_eq!(app.config.queue().tasks[2].kind, Kind::Spacer);
        assert_eq!(app.config.task_count(), 14);
        let rooms = app.config.queue().tasks[1].native_params()["facility"].clone();
        for room in ["AssistantChange", "Recycle"] {
            assert!(rooms.as_array().unwrap().contains(&json!(room)));
        }
    }

    #[test]
    fn special_tasks_are_separate_from_the_queue() {
        let mut app = App::with_config(Config::default(), Items::new());
        let queues = serde_json::to_value(&app.config.queues).unwrap();
        let _ = app.update(Navigate(Page::Special));
        assert_eq!(app.special.tool, special::Tool::Recruit);
        let _ = app.view();
        let _ = app.update(SelectTool(special::Tool::MiniGame));
        let _ = app.view();
        let _ = app.update(Recognize);
        assert!(app.run.is_none());
        let _ = app.update(Navigate(Page::Queue));
        assert_eq!(queues, serde_json::to_value(&app.config.queues).unwrap());
    }

    #[test]
    fn settings_and_depot_edits() {
        let mut app = App::with_config(Config::default(), Items::new());
        let _ = app.update(Navigate(Page::Settings));
        app.edit(Profile("Waydroid".into()));
        app.edit(Address("emulator-5554".into()));
        app.edit(Touch("maatouch".into()));
        app.edit(AdbLite(false));
        let _ = app.view();
        assert_eq!(app.run_config(Scope::Queue).settings.touch, "maatouch");
        let _ = app.update(Navigate(Page::Queue));
        app.config.queue_mut().selected = 7;
        app.edit(Plan(depot::Edit::Add));
        app.edit(Plan(depot::Edit::Set(18, "id", json!("3303"))));
        app.edit(Plan(depot::Edit::Move(18, 17)));
        assert_eq!(
            app.config.queue().tasks[7].params["plans"][17]["id"],
            "3303"
        );
        let _ = app.view();
        app.edit(Plan(depot::Edit::Remove(17)));
        assert_eq!(
            app.config.queue().tasks[7].params["plans"][17]["id"],
            "4001"
        );
    }

    #[test]
    fn preset_and_custom_stages() {
        let mut app = App::with_config(Config::default(), Items::new());
        app.config.queue_mut().selected = 3;
        for (code, label) in config::STAGES {
            app.edit(Stage(Some(code)));
            let task = &app.config.queue().tasks[3];
            assert_eq!(config::stage_label(code), label);
            assert!(!label.contains("Annihilation"));
            assert_eq!(task.native_params()["stage"], code);
            assert!(task.native_params().get("custom_stage").is_none());
            let _ = app.view();
        }
        app.edit(Stage(None));
        assert!(app.config.queue().tasks[3].validate().is_err());
        app.edit(Param("stage", json!("11-7")));
        assert_eq!(app.config.queue().tasks[3].native_params()["stage"], "11-7");
        assert_eq!(app.config.queue().tasks[3].params["custom_stage"], true);
    }

    #[test]
    fn shop_filters_match_chinese_game_names() {
        let params = config::Task::new(Kind::Mall).native_params();
        assert_eq!(params["buy_first"], json!(["招聘许可"]));
        let excluded = |name: &str| {
            params["blacklist"]
                .as_array()
                .unwrap()
                .iter()
                .any(|word| name.contains(word.as_str().unwrap()))
        };
        for name in [
            "碳",
            "碳素",
            "家具零件",
            "加急许可",
            "讯使",
            "嘉维尔",
            "坚雷",
        ] {
            assert!(excluded(name));
        }
        for name in ["招聘许可", "固源岩", "异铁", "糖"] {
            assert!(!excluded(name));
        }
    }

    #[test]
    fn params_and_persistence() -> Result<()> {
        let path = std::env::temp_dir().join(format!("simplemaa-{}.json", std::process::id()));
        let mut cfg = Config::load(&path)?;
        let p = &mut cfg.queue_mut().tasks[9].params;
        p["drop_id"] = json!("4001");
        assert!(cfg.queue().tasks[9].validate().is_err());
        cfg.queue_mut().tasks[9].params["drop_count"] = json!(1000);
        cfg.queue_mut().tasks[9].status = Status::Completed;
        cfg.settings.auto_update = false;
        save(&path, &cfg)?;
        let saved = Config::load(&path)?;
        assert_eq!(saved.queue().tasks[9].status, Status::Idle);
        assert!(!saved.settings.auto_update);
        std::fs::remove_file(path)?;
        let fight = saved.queue().tasks[9].native_params();
        assert_eq!(fight["drops"], json!({"4001":1000}));
        assert_eq!(fight["times"], i32::MAX);
        assert_eq!(fight["stone"], 0);
        assert_eq!(
            saved.queue().tasks[7].params["plans"]
                .as_array()
                .unwrap()
                .len(),
            18
        );
        assert_eq!(
            saved.queue().tasks[12].native_params()["select"],
            json!([4])
        );
        Ok(())
    }
}
