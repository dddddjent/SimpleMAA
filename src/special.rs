mod view;

use crate::config::data_dir;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Recruit,
    MiniGame,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Options {
    auto_select: bool,
    levels: [bool; 4],
    set_time: bool,
    minutes: [u16; 2],
    show_potential: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            auto_select: true,
            levels: [true; 4],
            set_time: true,
            minutes: [540; 2],
            show_potential: true,
        }
    }
}

impl Options {
    pub fn params(&self) -> Value {
        let levels: Vec<_> = (3..=6)
            .filter(|&n| self.auto_select && self.levels[n - 3])
            .collect();
        // AutoRecruitTask::is_calc_only_task checks for -1 in confirm.
        // This standalone task must never inherit the queue's Recruit options.
        json!({
            "confirm": [-1], "times": 0, "select": levels,
            "refresh": false, "force_refresh": false, "expedite": false,
            "set_time": self.set_time,
            "recruitment_time": {"3":self.minutes[0],"4":self.minutes[1],"5":540,"6":540}
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct Recognition {
    tags: [String; 5],
    result: Vec<Combination>,
    #[serde(skip)]
    selected: Vec<String>,
    #[serde(skip)]
    no_permit: bool,
}

#[derive(Debug, Deserialize)]
struct Combination {
    level: u8,
    tags: Vec<String>,
    opers: Vec<Operator>,
}

#[derive(Debug, Deserialize)]
struct Operator {
    id: String,
    level: u8,
    name: String,
}

impl Recognition {
    pub fn event(report: &mut Option<Self>, what: &str, details: &Value) -> Result<()> {
        match what {
            "RecruitResult" => {
                let result: Self =
                    serde_json::from_value(details.clone()).context("无法读取公招标签和组合")?;
                ensure!(!result.result.is_empty(), "MaaCore 未返回公招组合");
                *report = Some(result);
            }
            "RecruitTagsSelected" => {
                report.as_mut().context("缺少公招识别结果")?.selected =
                    serde_json::from_value(details["tags"].clone())?;
            }
            "RecruitNoPermit" => {
                report.as_mut().context("缺少公招识别结果")?.no_permit = true;
            }
            _ => {}
        }
        Ok(())
    }
}

struct Potentials {
    day: String,
    by_id: BTreeMap<String, u8>,
}

impl Potentials {
    fn read() -> Result<Option<Self>> {
        let path = data_dir().join("OperBox.json");
        if !path.try_exists()? {
            return Ok(None);
        }
        #[derive(Deserialize)]
        struct Snapshot {
            day: String,
            data: BoxData,
        }
        #[derive(Deserialize)]
        struct BoxData {
            own_opers: Vec<Owned>,
        }
        #[derive(Deserialize)]
        struct Owned {
            id: String,
            potential: u8,
        }
        let snapshot: Snapshot = serde_json::from_slice(&fs::read(path)?)?;
        let by_id = snapshot
            .data
            .own_opers
            .into_iter()
            .map(|o| (o.id, o.potential))
            .collect();
        Ok(Some(Self {
            day: snapshot.day,
            by_id,
        }))
    }
}

#[derive(Default)]
pub struct Panel {
    pub tool: Tool,
    pub result: Option<Box<Recognition>>,
    pub status: String,
    pub error: bool,
    potentials: Option<Potentials>,
}

impl Panel {
    pub fn begin(&mut self) -> Result<()> {
        self.result = None;
        self.error = false;
        self.status = "正在连接设备…".into();
        self.potentials = None;
        self.potentials = Potentials::read().context("读取干员潜能失败")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator_never_confirms_or_refreshes() {
        let mut options = Options::default();
        let p = options.params();
        assert_eq!(p["select"], json!([3, 4, 5, 6]));
        assert_eq!(p["set_time"], true);
        assert_eq!(
            p["recruitment_time"],
            json!({"3":540,"4":540,"5":540,"6":540})
        );
        options.levels[0] = false;
        options.minutes = [460, 500];
        let p = options.params();
        assert_eq!(p["select"], json!([4, 5, 6]));
        assert_eq!(p["recruitment_time"]["3"], 460);
        assert_eq!(p["recruitment_time"]["4"], 500);
        options.auto_select = false;
        options.set_time = false;
        let manual = options.params();
        assert_eq!(manual["select"], json!([]));
        assert_eq!(manual["set_time"], false);
        for params in [Options::default().params(), p, manual] {
            assert_eq!(params["confirm"], json!([-1]));
            assert_eq!(params["times"], 0);
            for flag in ["refresh", "force_refresh", "expedite"] {
                assert_eq!(params[flag], false);
            }
        }
    }

    #[test]
    fn saved_tool_choices_do_not_change_daily_recruit() -> Result<()> {
        use crate::config::{Config, Kind, save};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        let mut config = Config::default();
        let daily = |cfg: &Config| {
            cfg.queue()
                .tasks
                .iter()
                .find(|t| t.kind == Kind::Recruit)
                .unwrap()
                .native_params()
        };
        let expected = daily(&config);
        config.settings.recruit_tool.levels[0] = false;
        config.settings.recruit_tool.minutes[1] = 490;
        save(&path, &config)?;
        let saved = Config::load(&path)?;
        assert_eq!(daily(&saved), expected);
        let tool = saved.settings.recruit_tool.params();
        assert_eq!(tool["select"], json!([4, 5, 6]));
        assert_eq!(tool["recruitment_time"]["4"], 490);
        Ok(())
    }

    #[test]
    fn follows_core_order_and_only_marks_reported_selections() -> Result<()> {
        let mut report = None;
        let mut details = json!({
            "tags":["特种干员","群攻","医疗干员","先锋干员","近战位"],
            "result":[
                {"tags":["特种干员"],"level":4,"opers":[{"id":"char_236_rope","name":"暗索","level":4}]},
                {"tags":["近战位","群攻"],"level":3,"opers":[{"id":"char_281_popka","name":"泡普卡","level":3}]}
            ]
        });
        Recognition::event(&mut report, "RecruitResult", &details)?;
        assert!(report.as_ref().unwrap().selected.is_empty());
        Recognition::event(
            &mut report,
            "RecruitTagsSelected",
            &json!({"tags":["特种干员"]}),
        )?;
        let r = report.take().unwrap();
        assert_eq!(r.tags[3], "先锋干员");
        assert_eq!(r.result[0].level, 4);
        assert_eq!(r.result[1].opers[0].name, "泡普卡");
        assert_eq!(r.selected, ["特种干员"]);
        Recognition::event(&mut report, "RecruitResult", &details)?;
        Recognition::event(&mut report, "RecruitNoPermit", &Value::Null)?;
        let r = report.take().unwrap();
        assert!(r.no_permit && r.selected.is_empty());
        details["tags"] = json!(["特种干员"]);
        assert!(Recognition::event(&mut report, "RecruitResult", &details).is_err());
        Ok(())
    }
}
