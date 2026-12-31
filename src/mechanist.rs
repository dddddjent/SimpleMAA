//! 黑流树海特勤培训。游戏总览提供实际等级，结算只用来核对本次探索条件。
use crate::{
    Message,
    options::{Ui, choices, field, hint, number, section, toggle},
    rogue,
};
use anyhow::{Context, Result, ensure};
use iced::{
    Fill,
    widget::{button, column, pick_list, progress_bar, row, text},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum Target {
    Inspect,
    Level,
    Floor(u64),
    Ending,
    Battles,
    ScrapShops,
    Node(&'static str),
    Recruit(&'static str),
}
use Target::*;

#[derive(Clone, Copy)]
enum Training {
    Basic,
    Mastery,
    Module(u8),
}
use Training::*;

// 队列短名、培训目标、最低保密等级、探索条件、培训类别。
type Goal = (&'static str, &'static str, u64, Target, Training);
const GOALS: [Goal; 18] = [
    ("检查", "只检查培训进度", 0, Inspect, Basic),
    ("练级", "练到当前等级上限", 1, Level, Basic),
    ("精一", "精一 · 50 级并到达第 3 层", 1, Floor(3), Basic),
    ("精二", "精二 · 80 级并通关", 1, Ending, Basic),
    ("技能 4", "技能 4 级 · 到达第 5 层", 1, Floor(5), Basic),
    ("技能 7", "技能 7 级 · 通过 5 次战斗", 1, Battles, Basic),
    ("一技专一", "聚类分析 · 专一", 2, Ending, Mastery),
    ("一技专二", "聚类分析 · 专二", 2, Battles, Mastery),
    (
        "一技专三",
        "聚类分析 · 专三",
        5,
        Recruit("文明开化分队"),
        Mastery,
    ),
    ("二技专一", "协防术式 · 专一", 3, Ending, Mastery),
    ("二技专二", "协防术式 · 专二", 3, Node("duel"), Mastery),
    (
        "二技专三",
        "协防术式 · 专三",
        6,
        Recruit("开拓者分队"),
        Mastery,
    ),
    ("三技专一", "工程学十字星 · 专一", 4, Ending, Mastery),
    (
        "三技专二",
        "工程学十字星 · 专二",
        4,
        Node("portal"),
        Mastery,
    ),
    (
        "三技专三",
        "工程学十字星 · 专三",
        7,
        Recruit("地质调查分队"),
        Mastery,
    ),
    ("模组 1 级", "模组 1 级 · 开启 SO-α", 4, Battles, Module(1)),
    (
        "模组 2 级",
        "模组 2 级 · 多边贸易分队通关",
        4,
        Recruit("多边贸易分队"),
        Module(2),
    ),
    (
        "模组 3 级",
        "模组 3 级 · 通过 5 次秘境行商",
        0,
        ScrapShops,
        Module(3),
    ),
];

pub fn params() -> Value {
    json!({"goal":"练级", "opener":"塔露拉", "runs": 10, "delay_abort": true})
}

pub fn summary(p: &Value) -> &str {
    p["goal"].as_str().unwrap()
}

fn goal(p: &Value) -> Goal {
    *GOALS.iter().find(|g| p["goal"] == g.0).unwrap()
}

pub fn validate(p: &Value) -> Result<()> {
    ensure!(
        GOALS.iter().any(|g| p["goal"] == g.0),
        "请选择机械师培养目标"
    );
    ensure!(
        p["runs"]
            .as_u64()
            .is_some_and(|n| n <= i32::MAX as u64 && (n > 0 || matches!(goal(p).3, Inspect))),
        "请填写正整数局数上限"
    );
    if matches!(goal(p).3, Inspect) {
        return Ok(());
    }
    let run = exploration(p);
    ensure!(
        rogue::squads("BlackFlow").contains(&run["squad"].as_str().context("请选择分队")?),
        "请选择黑流树海分队"
    );
    ensure!(
        rogue::roles("BlackFlow").contains(&run["roles"].as_str().context("请选择职业组")?),
        "请选择黑流树海职业组"
    );
    ensure!(
        rogue::ENDINGS
            .iter()
            .any(|(id, _)| run["blackflow_strategy"] == *id),
        "培养需要完整结算，请选择结局路线"
    );
    rogue::validate(&run)
}

fn preset(p: &Value, name: &str) -> Value {
    let mut next = p.clone();
    next["opener"] = json!(name);
    let fields = next.as_object_mut().unwrap();
    fields.remove("roles");
    fields.remove("core_char_list");
    next
}

fn selected_difficulty(p: &Value) -> u64 {
    goal(p).2.max(p["difficulty"].as_u64().unwrap_or(0))
}

// 指定分队的任务只覆盖当次开局，保留自选配置。
fn exploration(p: &Value) -> Value {
    let mut run = rogue::params();
    run["starts_count"] = json!(1);
    run["investment_enabled"] = json!(false);
    run["difficulty"] = json!(selected_difficulty(p));
    if let Some(route) = p.get("blackflow_strategy") {
        run["blackflow_strategy"] = route.clone();
    }
    if let Recruit(squad) = goal(p).3 {
        run["squad"] = json!(squad);
        run["roles"] = json!("稳扎稳打");
        run["core_char_list"] = json!([{"name":"机械师","use_support":false}]);
        return run;
    }
    run["roles"] = json!(if p["opener"] == "塔露拉" {
        "取长补短"
    } else {
        "稳扎稳打"
    });
    run["core_char_list"] = json!([{"name":p["opener"],"use_support":false}]);
    for key in ["squad", "roles", "core_char_list", "use_nonfriend_support"] {
        if let Some(value) = p.get(key) {
            run[key] = value.clone();
        }
    }
    run
}

pub fn native_params(p: &Value) -> Value {
    rogue::native_params(&exploration(p))
}

pub fn reset_params(p: &Value) -> Option<Value> {
    if matches!(goal(p).3, Inspect) {
        return None;
    }
    // 让原生肉鸽处理当前页面和旧局，在首次点击「开始探索」之前停下。
    let mut reset = native_params(p);
    reset["starts_count"] = json!(0);
    Some(reset)
}

fn difficulty(minimum: u64, selected: u64) -> Ui<'static> {
    let options = (minimum..=rogue::max_difficulty("BlackFlow") as u64)
        .map(|n| {
            if n == minimum {
                format!("跟随目标 · N{n}")
            } else {
                format!("N{n}")
            }
        })
        .collect::<Vec<_>>();
    let current = options.get((selected - minimum) as usize).cloned();
    let labels = options.clone();
    field(
        "探索难度",
        pick_list(options, current, move |s| {
            let i = labels.iter().position(|label| label == &s).unwrap() as u64;
            Message::Param("difficulty", json!(if i == 0 { 0 } else { minimum + i }))
        })
        .width(Fill)
        .padding([6, 8])
        .text_size(14),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overview {
    level: u64,
    cap: u64,
    rank: u64,
}

impl Overview {
    pub fn description(self) -> String {
        let elite = match self.cap {
            50 => "精零",
            80 => "精一",
            90 => "精二",
            _ => unreachable!(),
        };
        format!(
            "{elite}  {} / {}  ·  技能 {} 级",
            self.level, self.cap, self.rank
        )
    }

    pub fn check(self, p: &Value) -> Result<Option<&'static str>> {
        let (name, _, _, target, training) = goal(p);
        match training {
            Basic => {}
            Mastery => ensure!(
                self.cap == 90 && self.rank == 7,
                "专精需要精二、技能 7 级，请先在特勤培训中点亮前置节点"
            ),
            Module(1) => ensure!(self.cap == 90, "请先晋升精二，再练到 60 级开启模组"),
            Module(_) => ensure!(
                self.cap == 90 && self.level >= 60,
                "模组升级需要精二 60 级，请先在特勤培训中开启模组"
            ),
        }
        match name {
            "精一" if self.cap >= 80 => return Ok(Some("已经精一或以上")),
            "精二" if self.cap == 90 => return Ok(Some("已经精二")),
            "精二" if self.cap == 50 => anyhow::bail!("请先完成精一晋升"),
            "技能 4" if self.rank >= 4 => return Ok(Some("技能已达 4 级或以上")),
            "技能 7" if self.rank == 7 => return Ok(Some("技能已达 7 级")),
            "技能 7" => ensure!(
                self.cap >= 80 && self.rank >= 4,
                "请先晋升精一并点亮技能 4 级"
            ),
            _ => {}
        }
        Ok(match target {
            Inspect => Some("已检查机械师培训进度"),
            Level if self.level == self.cap => Some(match self.cap {
                50 => "已满 50 级，请检查精一晋升条件 · 到达第 3 层",
                80 => "已满 80 级，请检查精二晋升条件 · N1 以上通关",
                90 => "机械师已满级",
                _ => unreachable!(),
            }),
            _ => None,
        })
    }

    pub fn review(self, p: &Value, explored: bool) -> Option<&'static str> {
        if !explored {
            return None;
        }
        let (name, _, _, target, training) = goal(p);
        match training {
            Module(1) if self.level < 60 => return None,
            Module(1) => {
                return Some("已达到精二 60 级并通过 5 次战斗，请在特勤培训中确认开启模组");
            }
            Module(2) => {
                return Some("已通关，请核对多边贸易分队和机械师招募记录，确认模组 2 级进度");
            }
            Module(3) => return Some("已通过 5 次秘境行商，请在特勤培训中确认模组 3 级进度"),
            _ => {}
        }
        Some(match name {
            "精一" | "精二" if self.level < self.cap => return None,
            "精一" | "精二" => "等级和探索条件已满足，请在特勤培训中确认晋升",
            _ if matches!(target, Recruit(_)) => {
                "已通关，请在特勤培训中确认分队、机械师招募及专三进度"
            }
            _ => "探索记录符合目标，请核对培训条件并手动点亮",
        })
    }
}

#[derive(Default)]
pub struct Report {
    level: Option<u64>,
    cap: Option<u64>,
    rank: Option<u64>,
    floor: u64,
    nodes: Vec<(String, Option<u64>)>,
    settlement: Option<Value>,
}

impl Report {
    pub fn event(&mut self, msg: i32, v: &Value) {
        let d = &v["details"];
        if msg == 20002 {
            let value = d["result"]["text"].as_str().and_then(|s| s.parse().ok());
            match d["task"].as_str() {
                Some("SimpleMAAMechanistLevel") => self.level = value,
                Some("SimpleMAAMechanistCap") => self.cap = value,
                Some("SimpleMAAMechanistRank") => self.rank = value,
                _ => {}
            }
        } else if msg == 20003 {
            match v["what"].as_str() {
                Some("BlackFlowMapSummary") if d["floor_from_ocr"] == true => {
                    if let Some(floor) = d["floor"].as_u64() {
                        self.floor = self.floor.max(floor);
                    }
                }
                Some("BlackFlowNodeResolution") if d["progress"] == "completed" => {
                    if let Some(kind) = d["node_type"].as_str() {
                        self.nodes.push((kind.into(), d["node"].as_u64()));
                    }
                }
                Some("RoguelikeSettlement") => self.settlement = Some(d.clone()),
                _ => {}
            }
        }
    }

    pub fn overview(&self) -> Result<Overview> {
        let level = self.level.context("未识别到机械师等级")?;
        let cap = self.cap.context("未识别到机械师等级上限")?;
        let rank = self.rank.context("未识别到机械师技能等级")?;
        ensure!(
            matches!(cap, 50 | 80 | 90) && (1..=cap).contains(&level) && matches!(rank, 1 | 4 | 7),
            "机械师培训进度异常 · 等级 {level}/{cap} · 技能 {rank}"
        );
        Ok(Overview { level, cap, rank })
    }

    pub fn has_settlement(&self) -> bool {
        self.settlement.is_some()
    }

    // 结算的 floor 是通过层数。抵达但未通过的楼层由实际地图补充。
    pub fn evaluate(&self, p: &Value, count: &mut u64) -> Result<bool> {
        let minimum = selected_difficulty(p);
        let d = self
            .settlement
            .as_ref()
            .context("缺少本局结算，已停止机械师培养")?;
        let difficulty = d["difficulty"].as_u64().context("未识别到结算难度")?;
        ensure!(
            difficulty >= minimum,
            "实际结算 N{difficulty}，目标需要 N{minimum} 或以上，请检查难度解锁情况"
        );
        Ok(match goal(p).3 {
            Inspect => unreachable!(),
            Level => false,
            Floor(n) => self.floor >= n || d["floor"].as_u64().context("缺少通过层数")? >= n,
            Ending | Recruit(_) => d["game_pass"].as_bool().context("缺少通关结果")?,
            Node(kind) => self.nodes.iter().any(|(node, _)| node == kind),
            Battles => {
                for field in ["combat", "emergency", "boss"] {
                    *count += d[field].as_u64().context("缺少结算战斗次数")?;
                }
                *count >= 5
            }
            ScrapShops => {
                // 未知的诡秘也可能开出秘境行商。按本局实际节点去重。
                let mut shops = BTreeSet::new();
                for (kind, id) in &self.nodes {
                    if kind == "scrap_shop" {
                        shops.insert(id.context("缺少秘境行商节点编号")?);
                    }
                }
                *count += shops.len() as u64;
                *count >= 5
            }
        })
    }
}

pub fn progress(p: &Value, count: u64) -> Option<String> {
    let unit = match goal(p).3 {
        Battles => "结算战斗",
        ScrapShops => "通过秘境行商",
        _ => return None,
    };
    Some(format!("本次累计{unit} {count} / 5"))
}

fn condition(p: &Value) -> &'static str {
    match goal(p).3 {
        Inspect => "只读等级上限、当前等级和技能等级，保留已有探索。",
        Level => "每局后检查等级。达到 50、80 或 90 级上限就停，避免满级后继续刷经验。",
        Floor(3) => "到达第 3 层。晋升精一还需要精零 50 级。",
        Floor(_) => "到达第 5 层。",
        Ending if summary(p) == "精二" => "达成任意结局。晋升精二还需要精一 80 级。",
        Ending => "达成任意结局。",
        Battles => "累计通过 5 次战斗。统计本次运行结算的普通、精英和领袖战斗。",
        ScrapShops => "常规行动任意难度。本次运行累计通过 5 次「秘境行商」，不计「诡意行商」。",
        Node("duel") => "完成 1 次「狭路相逢」。",
        Node(_) => "完成 1 次「误入奇境」。",
        Recruit(_) => "用指定分队招募自有机械师并通关。结算不含招募名单，通关后请核对培训节点。",
    }
}

pub fn view<'a>(p: &'a Value, roster: &'a rogue::Roster, recent: Option<Overview>) -> Ui<'a> {
    let (name, _, minimum, target, training) = goal(p);
    let mut form = column![
        section("黑流树海 · 特勤培训"),
        field(
            "目标",
            choices(GOALS.map(|g| (g.0, g.1)), name, |g| Message::Param(
                "goal",
                json!(g)
            ))
        ),
        text(condition(p)).size(14),
    ]
    .spacing(11);
    if !matches!(target, Inspect) {
        form = form.push(hint(
            "启动时按普通肉鸽流程重置黑流树海。遇到「继续探索」会放弃旧局，再检查培训进度。",
        ));
        let run = exploration(p);
        let route = rogue::ENDINGS
            .iter()
            .find(|(id, _)| run["blackflow_strategy"] == *id)
            .unwrap()
            .0;
        form = form
            .push(difficulty(minimum, run["difficulty"].as_u64().unwrap()))
            .push(field(
                "目标路线",
                choices(rogue::ENDINGS, route, |route| {
                    Message::Param("blackflow_strategy", json!(route))
                }),
            ))
            .push(number(p, "runs", "局数上限", "正整数"))
            .push(toggle(p, "delay_abort", "停止时等当前战斗结束"));
        if let Recruit(squad) = target {
            form = form
                .push(section("任务指定开局"))
                .push(text(format!("{squad} · 稳扎稳打 · 自有机械师")).size(14))
                .push(hint("切换回其他目标后恢复自选分队和开局干员。"));
        } else {
            let quick = |label: &'static str, name: &'static str| {
                button(text(label).size(13))
                    .padding([5, 8])
                    .on_press(Message::TaskParams(preset(p, name)))
            };
            form = form
                .push(
                    row![
                        quick("机械师带队", "机械师"),
                        quick("塔露拉", "塔露拉"),
                        quick("维什戴尔", "维什戴尔")
                    ]
                    .spacing(6),
                )
                .push(hint("快捷选择会替换职业组和开局干员，保留分队。"))
                .push(rogue::team(&run, roster, "BlackFlow", 0));
            if run["core_char_list"]
                .as_array()
                .unwrap()
                .iter()
                .any(|op| op["name"] == "机械师")
            {
                form = form.push(hint(
                    "机械师需要重装招募券。「稳扎稳打」和「坚不可摧」都提供重装券。",
                ));
            }
        }
        match training {
            Basic => {}
            Mastery => {
                form = form.push(hint(
                    "需要精二、技能 7 级。请先点亮所选技能的前一档专精，确认已解锁对应难度和分队。",
                ))
            }
            Module(1) => {
                form = form.push(hint(
                    "需要精二。未满 60 级时会继续练级，达到 60 级且战斗达标后停下。",
                ))
            }
            Module(_) => {
                form = form.push(hint(
                    "需要精二 60 级。请先在特勤培训中点亮上一级模组，程序无法读取当前模组等级。",
                ))
            }
        }
    }
    if let Some(info) = recent {
        form = form
            .push(section("最近一次识别"))
            .push(text(info.description()).size(14))
            .push(progress_bar(0.0..=info.cap as f32, info.level as f32).girth(6));
    }
    form = form.push(section("运行方式")).push(hint(
        "仅自动探索与检查。晋升、技能和模组请在游戏内手动点亮，出现「待确认」时队列停止。",
    ));
    form.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Kind, Task};

    fn select(name: &str) -> Value {
        let mut p = params();
        p["goal"] = json!(name);
        p
    }

    fn settled(d: Value) -> Report {
        let mut r = Report::default();
        r.event(20003, &json!({"what":"RoguelikeSettlement", "details":d}));
        r
    }

    #[test]
    fn every_goal_has_a_panel_and_bounded_explorations() {
        let mut task = Task::new(Kind::Mechanist);
        assert_eq!(task.params["goal"], "练级");
        assert!(Kind::ALL.contains(&Kind::Mechanist));
        for (name, _, difficulty, target, _) in GOALS {
            task.params = select(name);
            task.validate().unwrap();
            let _ = view(&task.params, &rogue::Roster::default(), None);
            if matches!(target, Inspect) {
                continue;
            }
            let n = task.native_params();
            assert_eq!(n["theme"], "BlackFlow");
            assert_eq!(n["mode"], 0);
            assert_eq!(n["difficulty"], difficulty);
            assert_eq!(n["starts_count"], 1);
            assert_eq!(n["blackflow_strategy"], "ending1");
            for flag in [
                "investment_enabled",
                "stop_at_final_boss",
                "stop_at_max_level",
            ] {
                assert_eq!(n[flag], false);
            }
            assert!(n.get("goal").is_none());
            assert!(n.get("runs").is_none());
        }
        task.params["runs"] = json!(0);
        assert!(task.validate().is_err());
        task.params["goal"] = json!("检查");
        assert!(task.validate().is_ok());
    }

    #[test]
    fn mechanist_can_lead_every_blackflow_squad() {
        let mut p = select("精一");
        p["runs"] = json!(999999);
        p["roles"] = json!("先手必胜");
        p["core_char_list"] = json!([{"name":"维什戴尔", "use_support":true}]);
        for squad in rogue::squads("BlackFlow") {
            p["squad"] = json!(squad);
            let chosen = preset(&p, "机械师");
            validate(&chosen).unwrap();
            let n = native_params(&chosen);
            assert_eq!(n["squad"], *squad);
            assert_eq!(n["roles"], "稳扎稳打");
            assert_eq!(
                n["core_char_list"],
                json!([{"name":"机械师","use_support":false}])
            );
            assert_eq!(n["starts_count"], 1);
            assert_eq!(chosen["runs"], 999999);
            assert_eq!(chosen["goal"], "精一");
        }
    }

    #[test]
    fn custom_team_survives_saving_and_mastery_goals() -> Result<()> {
        use crate::{App, Scope, config::Config, runner::Items};
        let mut cfg = Config::default();
        cfg.active = cfg
            .queues
            .iter()
            .position(|q| q.tasks[0].kind == Kind::Mechanist)
            .unwrap();
        let mut app = App::with_config(cfg, Items::new());
        let lineup = json!([
            {"name":"机械师","use_support":false},
            {"name":"阿米娅","use_support":true},
            {"name":"芙蓉","use_support":false}
        ]);
        for (key, value) in [
            ("squad", json!("堡垒战术分队")),
            ("roles", json!("坚不可摧")),
            ("core_char_list", lineup.clone()),
            ("use_nonfriend_support", json!(true)),
            ("difficulty", json!(3)),
            ("blackflow_strategy", json!("ending2")),
        ] {
            app.edit(Message::Param(key, value));
        }
        let _ = app.view();
        let before = app.run_config(Scope::Queue).queue().tasks[0].native_params();
        assert_eq!(before["squad"], "堡垒战术分队");
        assert_eq!(before["roles"], "坚不可摧");
        assert_eq!(before["core_char_list"], lineup);
        assert_eq!(before["use_nonfriend_support"], true);
        assert_eq!(before["difficulty"], 3);
        assert_eq!(before["blackflow_strategy"], "ending2");
        app.edit(Message::Param("goal", json!("三技专三")));
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        crate::config::save(&path, &app.config)?;
        let mut saved = Config::load(&path)?;
        let task = &mut saved.queue_mut().tasks[0];
        let locked = task.native_params();
        assert_eq!(locked["squad"], "地质调查分队");
        assert_eq!(locked["difficulty"], 7);
        assert_eq!(locked["use_nonfriend_support"], false);
        assert_eq!(
            locked["core_char_list"],
            json!([{"name":"机械师","use_support":false}])
        );
        task.params["goal"] = json!("模组 2 级");
        let module = task.native_params();
        assert_eq!(module["squad"], "多边贸易分队");
        assert_eq!(module["roles"], "稳扎稳打");
        assert_eq!(module["core_char_list"], locked["core_char_list"]);
        assert_eq!(module["difficulty"], 4);
        assert_eq!(module["blackflow_strategy"], "ending2");
        task.params["goal"] = json!("模组 3 级");
        assert_eq!(task.native_params(), before);
        task.params["goal"] = json!("练级");
        assert_eq!(task.native_params(), before);
        Ok(())
    }

    #[test]
    fn rejects_incompatible_training_settings_and_wrong_difficulty() {
        for (key, value) in [
            ("squad", json!("研究分队")),
            ("roles", json!("重装")),
            ("difficulty", json!(17)),
            ("blackflow_strategy", json!("burn")),
        ] {
            let mut p = params();
            p[key] = value;
            assert!(validate(&p).is_err());
        }
        let mut p = params();
        p["difficulty"] = json!(5);
        let run = settled(json!({"difficulty":1,"game_pass":true}));
        assert!(run.evaluate(&p, &mut 0).is_err());
        let early = Overview {
            level: 41,
            cap: 50,
            rank: 1,
        };
        assert!(early.check(&p).unwrap().is_none());
    }

    #[test]
    fn designated_squads_require_recruitment_and_a_clear() {
        for (name, difficulty, squad) in [
            ("一技专三", 5, "文明开化分队"),
            ("二技专三", 6, "开拓者分队"),
            ("三技专三", 7, "地质调查分队"),
            ("模组 2 级", 4, "多边贸易分队"),
        ] {
            let p = select(name);
            let n = native_params(&p);
            assert_eq!(n["difficulty"], difficulty);
            assert_eq!(n["squad"], squad);
            assert_eq!(n["roles"], "稳扎稳打");
            assert_eq!(
                n["core_char_list"],
                json!([{"name":"机械师","use_support":false}])
            );
            assert!(
                !settled(json!({"difficulty":difficulty, "game_pass":false}))
                    .evaluate(&p, &mut 0)
                    .unwrap()
            );
            assert!(
                settled(json!({"difficulty":difficulty-1, "game_pass":true}))
                    .evaluate(&p, &mut 0)
                    .is_err()
            );
            assert!(
                settled(json!({"difficulty":difficulty, "game_pass":true}))
                    .evaluate(&p, &mut 0)
                    .unwrap()
            );
        }
    }

    #[test]
    fn module_unlock_needs_elite_two_level_sixty_and_five_n4_battles() -> Result<()> {
        let p = select("模组 1 级");
        let ready = Overview {
            level: 60,
            cap: 90,
            rank: 4,
        };
        let early = Overview { level: 59, ..ready };
        let unpromoted = Overview { cap: 80, ..ready };
        for name in ["模组 1 级", "模组 2 级", "模组 3 级"] {
            let goal = select(name);
            assert!(unpromoted.check(&goal).is_err());
            assert!(ready.check(&goal)?.is_none());
            assert_eq!(early.check(&goal).is_ok(), name == "模组 1 级");
            assert!(ready.review(&goal, false).is_none());
            assert!(ready.review(&goal, true).unwrap().contains("模组"));
        }
        assert!(ready.check(&select("三技专一")).is_err());
        assert_eq!(native_params(&p)["difficulty"], 4);
        let mut count = 0;
        let run = |difficulty| {
            settled(json!({"difficulty":difficulty,"combat":1,"emergency":1,"boss":1}))
        };
        assert!(run(3).evaluate(&p, &mut count).is_err());
        assert_eq!(count, 0);
        assert!(!run(4).evaluate(&p, &mut count)?);
        assert!(run(5).evaluate(&p, &mut count)?);
        assert!(early.review(&p, true).is_none());
        assert!(ready.review(&p, true).is_some());
        Ok(())
    }

    #[test]
    fn module_three_counts_completed_scrap_shops_once_per_node_per_run() -> Result<()> {
        let p = select("模组 3 级");
        assert_eq!(native_params(&p)["difficulty"], 0);
        let mut first = settled(json!({"difficulty":0, "game_pass":false}));
        let mut count = 0;
        let shop = |id: u64| {
            json!({"what":"BlackFlowNodeResolution","details":{
                "node_type":"scrap_shop","event_name":"秘境行商","node":id,"progress":"completed"
            }})
        };
        for (field, value) in [("node_type", "shop"), ("progress", "pending")] {
            let mut event = shop(281475010265094);
            event["details"][field] = json!(value);
            first.event(20003, &event);
        }
        let mut route = shop(123);
        route["what"] = json!("BlackFlowRoutingDecision");
        first.event(20003, &route);
        let mut hidden = shop(562949953421314);
        hidden["details"]["event_name"] = json!("未知的诡秘");
        first.event(20003, &hidden);
        first.event(20003, &hidden);
        first.event(20003, &shop(844424963686406));
        assert!(!first.evaluate(&p, &mut count)?);
        assert_eq!(count, 2);
        assert_eq!(
            progress(&p, count).as_deref(),
            Some("本次累计通过秘境行商 2 / 5")
        );
        let mut next = settled(json!({"difficulty":1}));
        for id in [562949953421314, 844424963686410, 1125900007505922] {
            next.event(20003, &shop(id));
        }
        assert!(next.evaluate(&p, &mut count)?);
        assert_eq!(count, 5);
        let mut invalid = shop(123);
        invalid["details"]["node"] = Value::Null;
        next.event(20003, &invalid);
        assert!(next.evaluate(&p, &mut count).is_err());
        assert_eq!(count, 5);
        Ok(())
    }

    #[test]
    fn training_resets_with_native_roguelike_before_starting_a_new_run() {
        assert!(reset_params(&select("检查")).is_none());
        for (name, _, _, target, _) in GOALS {
            if matches!(target, Inspect) {
                continue;
            }
            let p = select(name);
            let mut reset = reset_params(&p).unwrap();
            assert_eq!(reset["theme"], "BlackFlow");
            assert_eq!(reset["starts_count"], 0);
            reset["starts_count"] = json!(1);
            assert_eq!(reset, native_params(&p));
        }
    }

    #[test]
    fn read_actual_training_not_pass_level_or_score() {
        let mut r = settled(json!({"difficulty":1,"score":779,"exp":"+825","game_pass":true}));
        assert!(r.overview().is_err());
        for (task, value) in [("Level", "39"), ("Cap", "50"), ("Rank", "1")] {
            let event = json!({"details":{"task":format!("SimpleMAAMechanist{task}"),"result":{"text":value}}});
            r.event(20002, &event);
        }
        let info = r.overview().unwrap();
        assert_eq!(
            info,
            Overview {
                level: 39,
                cap: 50,
                rank: 1
            }
        );
        assert!(info.check(&select("检查")).unwrap().is_some());
        assert!(info.check(&params()).unwrap().is_none());
        assert!(info.check(&select("一技专一")).is_err());
        assert!(info.check(&select("技能 7")).is_err());
        for cap in [50, 80, 90] {
            let full = Overview {
                level: cap,
                cap,
                ..info
            };
            assert!(full.check(&params()).unwrap().is_some());
        }
        r.level = Some(51);
        assert!(r.overview().is_err());
    }

    #[test]
    fn promotion_needs_level_and_exploration() {
        for (target, cap) in [("精一", 50), ("精二", 80)] {
            let p = select(target);
            let full = Overview {
                level: cap,
                cap,
                rank: 4,
            };
            assert!(full.review(&p, false).is_none());
            assert!(full.review(&p, true).is_some());
            let early = Overview {
                level: cap - 1,
                ..full
            };
            assert!(early.review(&p, true).is_none());
        }
    }

    #[test]
    fn floor_and_nodes_require_observation_not_planned_route() {
        let mut r = settled(json!({"difficulty":4,"floor":2}));
        let mut battles = 0;
        assert!(!r.evaluate(&select("精一"), &mut battles).unwrap());
        r.event(
            20003,
            &json!({"what":"BlackFlowMapSummary","details":{"floor":3,"floor_from_ocr":true}}),
        );
        assert!(r.evaluate(&select("精一"), &mut battles).unwrap());
        assert!(!r.evaluate(&select("技能 4"), &mut battles).unwrap());
        let p = select("三技专二");
        for (event, state) in [
            ("BlackFlowRoutingDecision", "completed"),
            ("BlackFlowNodeResolution", "pending"),
        ] {
            r.event(
                20003,
                &json!({"what":event,"details":{"node_type":"portal","progress":state}}),
            );
            assert!(!r.evaluate(&p, &mut battles).unwrap());
        }
        r.event(20003,&json!({"what":"BlackFlowNodeResolution","details":{"node_type":"portal","progress":"completed"}}));
        assert!(r.evaluate(&p, &mut battles).unwrap());
        assert!(!r.evaluate(&select("二技专二"), &mut battles).unwrap());
    }

    #[test]
    fn count_all_three_battle_types_across_runs_and_reject_missing_data() {
        let mut battles = 0;
        let p = select("一技专二");
        assert!(Report::default().evaluate(&p, &mut battles).is_err());
        for (normal, met) in [(1, false), (2, true)] {
            let r = settled(json!({"difficulty":2, "combat":normal, "emergency":1, "boss":0}));
            assert_eq!(r.evaluate(&p, &mut battles).unwrap(), met);
        }
        assert_eq!(battles, 5);
    }
}
