use anyhow::{Context, Result, ensure};
use chrono::{Datelike, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

pub fn runtime_dir() -> PathBuf {
    home().join(".local/lib/simplemaa")
}

pub const STAGES: [(&str, &str); 19] = [
    ("", "当前或上次关卡"),
    ("Annihilation", "当期剿灭"),
    ("Chernobog@Annihilation", "剿灭 · 切尔诺伯格"),
    ("LungmenOutskirts@Annihilation", "剿灭 · 龙门外环"),
    ("LungmenDowntown@Annihilation", "剿灭 · 龙门市区"),
    ("1-7", "固源岩 · 1-7"),
    ("AP-5", "红票 · AP-5"),
    ("CE-6", "龙门币 · CE-6"),
    ("LS-6", "作战记录 · LS-6"),
    ("CA-5", "技能书 · CA-5"),
    ("SK-5", "碳素 · SK-5"),
    ("PR-A-1", "医疗 / 重装芯片 · PR-A-1"),
    ("PR-A-2", "医疗 / 重装芯片组 · PR-A-2"),
    ("PR-B-1", "术师 / 狙击芯片 · PR-B-1"),
    ("PR-B-2", "术师 / 狙击芯片组 · PR-B-2"),
    ("PR-C-1", "先锋 / 辅助芯片 · PR-C-1"),
    ("PR-C-2", "先锋 / 辅助芯片组 · PR-C-2"),
    ("PR-D-1", "近卫 / 特种芯片 · PR-D-1"),
    ("PR-D-2", "近卫 / 特种芯片组 · PR-D-2"),
];

pub fn stage_label(stage: &str) -> &str {
    STAGES.iter().find(|s| s.0 == stage).map_or(stage, |s| s.1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Method<'a>(pub &'a str);

impl fmt::Display for Method<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            "General" => "通用模式",
            "BlueStacks" => "蓝叠模拟器",
            "LDPlayer" => "雷电模拟器",
            "Androws" => "应用宝模拟器",
            "Nox" => "夜神模拟器",
            "XYAZ" => "逍遥模拟器",
            "Compatible" => "兼容模式",
            "SecondResolution" => "第二分辨率",
            "CapWithShell" => "Shell 截图",
            "CompatMac" => "macOS 兼容模式",
            "CompatPOSIXShell" => "POSIX Shell 兼容模式",
            "MuMuEmulator12" => "MuMu 模拟器 12",
            "MuMuArm" => "MuMu 模拟器 ARM",
            "AVD" => "安卓虚拟设备（AVD）",
            "WSA" => "安卓子系统（WSA）",
            "adb" => "ADB 触控",
            "maatouch" => "MaaTouch",
            "minitouch" => "Minitouch",
            "MaaFwAdb" => "MaaFw ADB",
            name => name,
        })
    }
}

pub const ROOMS: [(&str, &str); 11] = [
    ("Mfg", "制造站"),
    ("Trade", "贸易站"),
    ("Control", "控制中枢"),
    ("Power", "发电站"),
    ("Reception", "会客室"),
    ("Office", "办公室"),
    ("Dorm", "宿舍"),
    ("Processing", "加工站"),
    ("Training", "训练室"),
    ("Recycle", "回收站"),
    ("AssistantChange", "副手换人"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Spacer,
    StartUp,
    Infrast,
    Fight,
    OperProgress,
    DepotMaintain,
    Recruit,
    Mall,
    Award,
    UserDataUpdate,
    Roguelike,
    Mechanist,
    Reclamation,
}
use Kind::*;

impl Kind {
    pub const ALL: [Kind; 13] = [
        Spacer,
        StartUp,
        Infrast,
        Fight,
        OperProgress,
        DepotMaintain,
        Recruit,
        Mall,
        Award,
        UserDataUpdate,
        Roguelike,
        Mechanist,
        Reclamation,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Spacer => "分隔行",
            StartUp => "开始唤醒",
            Infrast => "基建换班",
            Fight => "理智作战",
            OperProgress => "干员培养",
            DepotMaintain => "库存保持",
            Recruit => "自动公招",
            Mall => "信用收支",
            Award => "领取奖励",
            UserDataUpdate => "更新数据",
            Roguelike => "自动肉鸽",
            Mechanist => "机械师培养",
            Reclamation => "生息演算",
        }
    }
}
impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Running,
    Completed,
    Review,
    Failed,
    Skipped,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    #[serde(skip)]
    pub status: Status,
    pub kind: Kind,
    pub enabled: bool,
    pub name: String,
    pub params: Value,
}

impl Task {
    pub fn new(kind: Kind) -> Self {
        let params = match kind {
            Spacer => Value::Null,
            StartUp => json!({"client_type":"Official","start_game_enabled":true}),
            Infrast => json!({
                "facility": ROOMS.map(|r| r.0), "drones":"Money", "threshold":0.3,
                "dorm_trust_enabled":true, "dorm_notstationed_enabled":true, "replenish":true,
                "reception_message_board":true, "reception_clue_exchange":true,
                "reception_send_clue":true, "continue_training":false
            }),
            Fight => {
                json!({"stage":"", "times":0, "series":0, "medicine":0, "medicine_expire_days":0,
                            "drop_id":"", "drop_count":0})
            }
            OperProgress => json!({"plans":[]}),
            DepotMaintain => json!({"plans":[], "auto_series":false, "only_first":false}),
            Recruit => json!({"times":4, "refresh":true, "force_refresh":true, "expedite":false,
                              "confirm":[3,4], "set_time":true, "recruitment_time":{"3":540,"4":540}}),
            Mall => json!({"visit_friends":true, "shopping":true, "credit_fight":false,
                           "buy_first":"招聘许可", "blacklist":"碳；家具；加急许可",
                           "only_buy_discount":false, "reserve_max_credit":false}),
            Award => json!({"award":true, "mail":false, "recruit":false, "orundum":false,
                            "mining":false,"specialaccess":false,"signinevent":false}),
            UserDataUpdate => json!({"oper_box":true, "depot":true, "interval":"每周"}),
            Roguelike => crate::rogue::params(),
            Mechanist => crate::mechanist::params(),
            Reclamation => json!({"theme":"RelaunchAnchor", "mode":16}),
        };
        Self {
            kind,
            status: Status::Idle,
            name: String::new(),
            enabled: kind != Spacer,
            params,
        }
    }

    fn fight(name: &str, stage: &str, enabled: bool) -> Self {
        let mut task = Self::new(Fight);
        task.enabled = enabled;
        task.name = name.into();
        task.params["stage"] = json!(stage);
        task
    }

    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        if self.kind == Fight && self.params["stage"] != "" {
            let stage = self.params["stage"].as_str().unwrap();
            return stage_label(stage).to_owned();
        }
        self.kind.to_string()
    }

    pub fn validate(&self) -> Result<()> {
        let p = &self.params;
        match self.kind {
            Roguelike => crate::rogue::validate(p)?,
            Mechanist => crate::mechanist::validate(p)?,
            Reclamation => crate::reclamation::validate(p)?,
            Fight => {
                ensure!(
                    p["custom_stage"] != true || p["stage"] != "",
                    "请填写自定义关卡编号"
                );
                ensure!(
                    (-1..=10).contains(&p["series"].as_i64().unwrap()),
                    "代理倍率应为 -1 到 10"
                );
                ensure!(
                    (p["drop_id"] == "") == (p["drop_count"] == 0),
                    "请同时选择掉落物品并填写目标数量"
                );
            }
            Infrast => ensure!(
                !p["facility"].as_array().unwrap().is_empty(),
                "请至少选择一个设施"
            ),
            Recruit => ensure!(p["times"] != 0, "公招次数应大于 0"),
            OperProgress => {
                for plan in p["plans"].as_array().unwrap() {
                    let name = plan["name"].as_str().unwrap().trim();
                    ensure!(!name.is_empty(), "请填写干员名");
                    if name == "阿米娅" {
                        ensure!(
                            matches!(plan["role"].as_str(), Some("Caster" | "Warrior" | "Medic")),
                            "请选择阿米娅的职业"
                        );
                    }
                    let mastery = plan
                        .get("skill_mastery")
                        .map(|v| serde_json::from_value::<[u8; 3]>(v.clone()))
                        .transpose()
                        .context("请为三个技能分别指定 0 到 3 的专精目标")?
                        .unwrap_or_default();
                    ensure!(
                        mastery.iter().all(|n| *n <= 3),
                        "{name} 的技能专精目标不能超过专三"
                    );
                    ensure!(
                        plan["elite"].as_u64().is_some_and(|n| n > 0)
                            || plan["skill_level"].as_u64().is_some_and(|n| n > 0)
                            || mastery != [0; 3],
                        "请为{name}选择精英化、技能等级或专精目标"
                    );
                }
            }
            DepotMaintain => {
                for plan in p["plans"].as_array().unwrap() {
                    ensure!(
                        plan["stage"] != "" && plan["id"] != "" && plan["count"] != 0,
                        "请补全库存计划的关卡、物品和数量"
                    );
                }
            }
            _ => {}
        }
        Ok(())
    }

    // Compound jobs are expanded by the runner after reading recognition results.
    pub fn native_params(&self) -> Value {
        let mut p = self.params.clone();
        match self.kind {
            Roguelike => return crate::rogue::native_params(&self.params),
            Mechanist => return crate::mechanist::native_params(&self.params),
            Reclamation => return crate::reclamation::native_params(&self.params),
            Fight => {
                p.as_object_mut().unwrap().remove("custom_stage");
                let id = p.as_object_mut().unwrap().remove("drop_id").unwrap();
                let count = p.as_object_mut().unwrap().remove("drop_count").unwrap();
                if count != 0 {
                    p["drops"] = json!({(id.as_str().unwrap()): count});
                }
                if p["times"] == 0 {
                    p["times"] = json!(i32::MAX);
                }
                p["client_type"] = json!("Official");
                p["stone"] = json!(0);
            }
            Recruit => {
                p["select"] = json!(
                    p["confirm"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|n| **n != 3)
                        .collect::<Vec<_>>()
                )
            }
            Mall => {
                for k in ["buy_first", "blacklist"] {
                    let mut items: Vec<_> = p[k]
                        .as_str()
                        .unwrap()
                        .split([';', '；'])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    if k == "blacklist" {
                        items.extend(["讯使", "嘉维尔", "坚雷"]);
                    }
                    p[k] = json!(items);
                }
            }
            OperProgress => {
                for plan in p["plans"].as_array_mut().unwrap() {
                    plan["name"] = json!(plan["name"].as_str().unwrap().trim());
                    if plan["skill_mastery"] == json!([0, 0, 0]) {
                        plan.as_object_mut().unwrap().remove("skill_mastery");
                    }
                    plan.as_object_mut()
                        .unwrap()
                        .retain(|_, v| *v != 0 && *v != "");
                }
            }
            UserDataUpdate | DepotMaintain | Spacer => unreachable!(),
            _ => {}
        }
        p
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub profile: String,
    pub touch: String,
    pub adb_lite: bool,
    pub auto_update: bool,
    #[serde(default)]
    pub recruit_tool: crate::special::Options,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profile: "General".into(),
            touch: "adb".into(),
            adb_lite: false,
            auto_update: true,
            recruit_tool: crate::special::Options::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub settings: Settings,
    pub adb: String,
    pub address: String,
    pub gpu: u32,
    pub active: usize,
    pub queues: Vec<Queue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Queue {
    pub name: String,
    pub selected: usize,
    pub tasks: Vec<Task>,
    #[serde(skip)]
    pub deleted: Option<(usize, Task)>,
}

impl Queue {
    pub fn new(name: &str, tasks: Vec<Task>) -> Self {
        Self {
            name: name.into(),
            selected: 0,
            tasks,
            deleted: None,
        }
    }

    pub fn duplicate(&self, name: &str) -> Self {
        let mut copy = Self::new(name, self.tasks.clone());
        copy.selected = self.selected;
        for task in &mut copy.tasks {
            task.status = Status::Idle;
        }
        copy
    }
}

impl Default for Config {
    fn default() -> Self {
        let mut depot = Task::new(DepotMaintain);
        let mut plans = vec![json!({"stage":"CA-5", "id":"3303", "count":100})];
        for level in [2, 1] {
            for (group, ids) in [
                ("A", [326, 323]),
                ("B", [325, 324]),
                ("C", [321, 327]),
                ("D", [322, 328]),
            ] {
                for id in ids {
                    plans.push(json!({"stage":format!("PR-{group}-{level}"), "id":format!("{id}{level}"), "count":20}));
                }
            }
        }
        plans.push(json!({"stage":"CE-6","id":"4001","count":10_000_000}));
        depot.params["plans"] = Value::Array(plans);
        let daily = Queue {
            name: "日常".into(),
            deleted: None,
            selected: 9,
            tasks: vec![
                Task::new(StartUp),
                Task::new(Infrast),
                Task::new(Spacer),
                Task::fight("剿灭", "Annihilation", true),
                Task::fight("", "PR-D-2", false),
                Task::fight("活动", "", false),
                Task::new(OperProgress),
                depot,
                Task::fight("红票", "AP-5", true),
                Task::fight("龙门币", "CE-6", true),
                Task::fight("经验", "LS-6", true),
                Task::new(Spacer),
                Task::new(Recruit),
                Task::new(Mall),
                Task::new(Award),
                Task::new(UserDataUpdate),
                Task::new(Spacer),
            ],
        };
        Self {
            settings: Settings::default(),
            adb: "/usr/bin/adb".into(),
            address: "192.168.240.112:5555".into(),
            gpu: 0,
            active: 0,
            queues: vec![
                daily,
                Queue::new("肉鸽", vec![Task::new(Roguelike)]),
                Queue::new("生息演算", vec![Task::new(Reclamation)]),
                Queue::new("机械师培养", vec![Task::new(Mechanist)]),
            ],
        }
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap())
}
pub fn data_dir() -> PathBuf {
    home().join(".local/share/simplemaa")
}
pub fn config_dir() -> PathBuf {
    home().join(".config/simplemaa")
}
pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}

impl Config {
    pub fn queue(&self) -> &Queue {
        &self.queues[self.active]
    }

    pub fn queue_mut(&mut self) -> &mut Queue {
        &mut self.queues[self.active]
    }

    pub fn task_count(&self) -> usize {
        self.queue()
            .tasks
            .iter()
            .filter(|t| t.kind != Spacer)
            .count()
    }

    pub fn enabled_tasks(&self) -> impl Iterator<Item = (usize, &Task)> {
        self.queue()
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind != Spacer && t.enabled)
    }

    pub fn load(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            save(path, &Self::default())?;
        }
        let config: Self =
            serde_json::from_slice(&fs::read(path)?).context("读取 SimpleMAA 配置失败")?;
        ensure!(config.active < config.queues.len(), "当前队列不存在");
        for queue in &config.queues {
            ensure!(
                queue.selected < queue.tasks.len().max(1),
                "队列「{}」的选中行无效",
                queue.name
            );
        }
        Ok(config)
    }
}

// 国服日期在北京时间凌晨 4 时切换。
pub fn game_day() -> NaiveDate {
    (Utc::now() + TimeDelta::hours(4)).date_naive()
}

pub fn is_open(stage: &str, date: NaiveDate) -> bool {
    let day = date.weekday().number_from_monday();
    match stage {
        "CE-6" => matches!(day, 2 | 4 | 6 | 7),
        "AP-5" => matches!(day, 1 | 4 | 6 | 7),
        "CA-5" => matches!(day, 2 | 3 | 5 | 7),
        "SK-5" => matches!(day, 1 | 3 | 5 | 6),
        "PR-A-1" | "PR-A-2" => matches!(day, 1 | 4 | 5 | 7),
        "PR-B-1" | "PR-B-2" => matches!(day, 1 | 2 | 5 | 6),
        "PR-C-1" | "PR-C-2" => matches!(day, 3 | 4 | 6 | 7),
        "PR-D-1" | "PR-D-2" => matches!(day, 2 | 3 | 6 | 7),
        _ => true,
    }
}
