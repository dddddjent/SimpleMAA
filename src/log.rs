use crate::config::{Kind, ROOMS};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Good,
    Warn,
    Error,
    Detail,
}

use Level::*;
type Line = (Level, String);

fn list(values: &Value) -> String {
    values
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("、")
}

fn task_name(chain: &str) -> &str {
    match chain {
        "Depot" => "仓库识别",
        "OperBox" => "干员识别",
        _ => match serde_json::from_value::<Kind>(Value::from(chain)) {
            Ok(kind) => kind.label(),
            Err(_) => chain,
        },
    }
}

fn capture_name(method: &str) -> &str {
    match method {
        "RawByNc" => "原图直传（RawByNc）",
        "RawWithGzip" => "Gzip 压缩",
        "Encode" => "PNG 编码",
        other => other,
    }
}

fn connection(what: &str, d: &Value) -> Option<Line> {
    Some(match what {
        "Connected" => (Good, format!("已连接 {}", d["address"].as_str()?)),
        "ConnectFailed" => (Error, "ADB 连接失败".into()),
        "Reconnecting" => (Warn, "连接中断，正在重连".into()),
        "Reconnected" => (Good, "已重新连接".into()),
        "Disconnect" => (Error, "设备已断开".into()),
        "ResolutionGot" => (
            Detail,
            format!("画面分辨率 {} × {}", d["width"], d["height"]),
        ),
        "ResolutionChanged" => (Error, "画面分辨率已改变，请重新连接".into()),
        "ResolutionError" => (Error, "无法获取画面分辨率".into()),
        "UnsupportedResolution" => (
            Error,
            format!("不支持的分辨率 {} × {}", d["width"], d["height"]),
        ),
        "TouchModeNotAvailable" => (Error, "触控模式不可用".into()),
        "ScreencapFailed" => (Error, "设备截图失败".into()),
        "FastestWayToScreencap" => {
            let selected = d["method"].as_str()?;
            let mut lines = vec![format!("已选{} · {} ms", capture_name(selected), d["cost"])];
            for item in d["alternatives"].as_array().into_iter().flatten() {
                let method = item["method"].as_str()?;
                if method == selected {
                    continue;
                }
                let cost = match item["cost"].as_str() {
                    Some("???") => "不可用".into(),
                    Some(n) => format!("{n} ms"),
                    None => format!("{} ms", item["cost"]),
                };
                lines.push(format!("{} · {cost}", capture_name(method)));
            }
            (Detail, lines.join("\n"))
        }
        _ => return None,
    })
}

fn drops(d: &Value) -> String {
    let mut lines = vec![format!(
        "{} 累计掉落",
        d["stage"]["stageCode"].as_str().unwrap_or_default()
    )];
    let mut stats: Vec<_> = d["stats"].as_array().into_iter().flatten().collect();
    stats.sort_by_key(|item| std::cmp::Reverse(item["addQuantity"].as_u64()));
    if stats.is_empty() {
        lines.push("无掉落".into());
    }
    for item in stats {
        let name = match item["itemName"].as_str() {
            Some("furni") => "家具",
            Some(name) => name,
            None => "未知物品",
        };
        let mut line = format!("{name} × {}", item["quantity"]);
        if let Some(add) = item["addQuantity"].as_u64().filter(|n| *n > 0) {
            line.push_str(&format!("  (+{add})"));
        }
        lines.push(line);
    }
    if let Some(n) = d["cur_times"].as_u64().filter(|n| *n > 0) {
        lines.push(format!("本次作战 {n} 次"));
    }
    if let Some([done, max]) = d["annihilation_weekly_process"]
        .as_array()
        .map(Vec::as_slice)
    {
        lines.push(format!("本周剿灭 {done} / {max}"));
    }
    lines.join("\n")
}

fn extra(what: &str, d: &Value) -> Option<Line> {
    Some(match what {
        "SanityBeforeStage" => (
            Detail,
            format!(
                "当前理智 {} / {}",
                d["current_sanity"].as_u64()?,
                d["max_sanity"].as_u64()?
            ),
        ),
        "FightTimes" if d["finished"] == true => (Info, "已达到作战次数上限".into()),
        "FightTimes" => (
            Detail,
            format!(
                "已完成 {} 次 · 计划连战 {} 次 · 预计消耗 {} 理智",
                d["times_finished"],
                d["series"].as_u64()?,
                d["sanity_cost"]
            ),
        ),
        "StageDrops" => (Good, drops(d)),
        "ExceededLimit" if d["task"] == "EmployLeaveConfirm" => (
            Warn,
            format!(
                "应急助力 · 已点「确认离开」{} 次，仍检测到按钮",
                d["exec_times"]
            ),
        ),
        "BlackFlowStrategyStarted" => {
            let route = match d["profile"].as_str()? {
                "ending1" => "一结局「强制重启」",
                "ending2" => "二结局「维度重构」",
                "ending3" => "三结局「纠缠，调和」",
                "investment" => "投资",
                "burn" => "快速前往第三层",
                "burn_with_investment" => "投资后前往第三层",
                "start_run_animals" => "准备局培育动物",
                "start_run_rewards" | "start_run_rewards_with_investment" => "刷开局奖励",
                _ => "开始探索",
            };
            (Info, format!("黑流树海 · {route}"))
        }
        "StageInfo" => (Info, format!("进入关卡 · {}", d["name"].as_str()?)),
        "StageInfoError" => (Warn, "未识别到关卡信息".into()),
        "RoguelikeCombatEnd" => (Detail, "肉鸽战斗结束".into()),
        "RoguelikeInvestment" => (
            Good,
            format!(
                "投资 {} 锭 · 累计 {} 锭 · 现有储备 {} 锭",
                d["count"].as_u64()?,
                d["total"].as_u64()?,
                d["deposit"].as_u64()?
            ),
        ),
        "RoguelikeInvestmentReachFull" => (Info, "储备源石锭已满".into()),
        "RoguelikeInvestmentReachLimit" => (Info, "已达到投资次数上限".into()),
        "RoguelikeSettlement" => {
            let passed = d["game_pass"] == true;
            let result = if passed { "通关" } else { "探索结束" };
            let mut line = format!("肉鸽{result} · 第 {} 层", d["floor"].as_u64()?);
            if let Some(score) = d["score"].as_u64() {
                line.push_str(&format!(" · 得分 {score}"));
            }
            (if passed { Good } else { Info }, line)
        }
        "UseMedicine" => (
            Info,
            format!(
                "使用{}理智药 × {}",
                if d["is_expiring"] == true {
                    "临期"
                } else {
                    ""
                },
                d["count"]
            ),
        ),
        "AnnihilationEntryNotFound" => (Warn, "终端待办中未找到剿灭入口，可能本周已完成".into()),
        "StageQueueUnableToAgent" => (Warn, format!("{} 无法代理作战", d["stage_code"].as_str()?)),
        "RecruitTagsDetected" => (Detail, format!("识别标签  {}", list(&d["tags"]))),
        "RecruitSpecialTag" => (Warn, format!("发现稀有标签  {}", d["tag"].as_str()?)),
        "RecruitPreservedTag" => (Warn, format!("保留标签  {}", d["tag"].as_str()?)),
        "RecruitTagsSelected" => {
            let tags = list(&d["tags"]);
            (
                Info,
                if tags.is_empty() {
                    "未选择标签".into()
                } else {
                    format!("选中标签  {tags}")
                },
            )
        }
        "RecruitTagsRefreshed" => (
            Detail,
            format!("已刷新标签 {} / {}", d["count"], d["refresh_limit"]),
        ),
        "RecruitResult" => {
            let level = d["level"].as_u64()?;
            let mut message = format!("最佳组合保底 {level} 星");
            if level >= 4 {
                let tags = list(&d["result"][0]["tags"]);
                message.push_str(&format!("  {tags}"));
            }
            (if level >= 5 { Warn } else { Info }, message)
        }
        "RecruitNoPermit" => (Warn, "招聘许可不足".into()),
        "RecruitPermitReserved" => (Info, format!("保留剩余 {} 张招聘许可", d["current"])),
        "RecruitPermitCountRecognitionFailed" => (Warn, "未识别到招聘许可数量，跳过此栏".into()),
        "EnterFacility" => {
            let key = d["facility"].as_str()?;
            let room = ROOMS.iter().find(|r| r.0 == key).map_or(key, |r| r.1);
            (Info, format!("进入 {room} {:02}", d["index"].as_i64()? + 1))
        }
        "NotEnoughStaff" => (Warn, "可用干员不足".into()),
        "ProductIncorrect" => (Warn, "当前产物与计划不符".into()),
        "ProductUnknown" => (Warn, "未识别到设施产物".into()),
        "ProductChanged" => (Info, "已切换产物".into()),
        "ProductChangeFail" => (Error, "切换产物失败".into()),
        "InfrastTrainingIdle" => (Detail, "训练室空闲".into()),
        "InfrastTrainingCompleted" => (
            Good,
            format!(
                "{} · {} 专精完成",
                d["operator"].as_str()?,
                d["skill"].as_str()?
            ),
        ),
        "InfrastTrainingTimeLeft" => (
            Info,
            format!(
                "{} · {} 专精剩余 {}",
                d["operator"].as_str()?,
                d["skill"].as_str()?,
                d["time"].as_str()?
            ),
        ),
        "CreditFullOnlyBuyDiscount" => (Warn, "信用已满，仍只购买打折商品".into()),
        "DepotInfo" if d["done"] == true => {
            let data = serde_json::from_str::<Value>(d["data"].as_str()?).ok()?;
            (
                Info,
                format!("识别到 {} 种库存物品", data.as_object()?.len()),
            )
        }
        "OperBoxInfo" if d["done"] == true => (
            Info,
            format!("识别到 {} 名干员", d["own_opers"].as_array()?.len()),
        ),
        "MaterialSynthesisCraft" => (
            Info,
            format!(
                "准备加工 {} × {}",
                d["material"].as_str()?,
                d["count"].as_u64()?
            ),
        ),
        "OperProgressDetail" => {
            let name = d["name"].as_str()?;
            let reason = match d["result_detail"].as_str().unwrap_or_default() {
                "ResourceInsufficient" => "材料不足",
                "OperatorNotFound" => "未找到干员",
                "PrerequisiteNotMet" => "未满足前置培养条件",
                "ChipNotCraftable" => "无法合成所需芯片",
                "FormulaLocked" => "配方尚未解锁",
                "Unsupported" => "不支持此培养目标",
                "RecognitionFailed" => "页面识别失败",
                "TrainingRoomBusy" => "训练室已占用",
                "Interrupt" => "任务中断",
                detail => detail,
            };
            match d["result"].as_str()? {
                "Success" if d["elite"].is_number() => {
                    (Good, format!("{name} 已达到精英 {}", d["elite"]))
                }
                "Success" if d["skill_level"].is_number() => {
                    (Good, format!("{name} 技能已达到 {} 级", d["skill_level"]))
                }
                "Success" => {
                    let (skill, target) = d["skill_mastery"]
                        .as_array()?
                        .iter()
                        .enumerate()
                        .find(|(_, level)| level.as_u64().is_some_and(|n| n > 0))?;
                    let level = ["专一", "专二", "专三"][target.as_u64()? as usize - 1];
                    let label = format!("{name} · {}技能", ["一", "二", "三"][skill]);
                    match reason {
                        "AlreadySatisfied" => (Good, format!("{label} 已达{level}")),
                        "PrerequisiteTraining" => {
                            (Info, format!("{label} 已启动{level}训练，完成后需继续专精"))
                        }
                        _ => (Info, format!("{label} 已启动{level}训练")),
                    }
                }
                "Skipped" => (Warn, format!("已跳过 {name} · {reason}")),
                _ => (Error, format!("{name} 培养失败 · {reason}")),
            }
        }
        "OperProgressSummary" => (
            if d["failed"] == 0 { Info } else { Warn },
            format!(
                "培养成功 {} 项 · 失败 {} 项 · 跳过 {} 项",
                d["success"], d["failed"], d["skipped"]
            ),
        ),
        _ => return None,
    })
}

// Only surface meaningful milestones from the large volume of recognition
// and touch callbacks. MaaCore retains the individual steps in asst.log.
fn process(id: i32, d: &Value) -> Option<Line> {
    let task = d["task"].as_str()?.rsplit('@').next()?;
    let (level, text) = match (id, task) {
        (20001, "StartExplore") => {
            return Some((
                Info,
                format!(
                    "开始探索 · {} / {}",
                    d["exec_times"].as_u64()?,
                    d["max_times"].as_u64()?
                ),
            ));
        }
        (20002, "MasterySelectSkill1") => (Info, "已点击一技能，等待专精确认页"),
        (20002, "MasterySelectSkill2") => (Info, "已点击二技能，等待专精确认页"),
        (20002, "MasterySelectSkill3") => (Info, "已点击三技能，等待专精确认页"),
        (20002, "RA1-OpenConstruction") => (Info, "RA-1 · 开启建设"),
        (20002, "RA1-DeliverWood") => (Detail, "RA-1 · 交付木材"),
        (20002, "RA1-DeliverStone") => (Detail, "RA-1 · 交付石材"),
        (20002, "RA1-FinishConstruction") => (Good, "RA-1 · 本轮建设完成"),
        (20002, "RA4-OpenConstruction") => (Info, "RA-4 · 开启建设"),
        (20002, "RA4-FinishConstruction") => (Good, "RA-4 · 本轮建设完成"),
        (20002, "RA15-OpenConstruction") => (Info, "RA-15 · 开启建设"),
        (20002, "RA15-FinishConstruction") => (Good, "RA-15 · 本轮建设完成"),
        (20001, "StartButton2" | "AnnihilationConfirm") => (Info, "开始作战"),
        (20001, "StoneConfirm") => (Warn, "使用源石恢复理智"),
        (20001, "AbandonAction" | "FightMissionFailedAndStop") => (Error, "代理作战失败"),
        (20001, "OfflineConfirm" | "OfflineConfirmAfterBattle") => (Error, "游戏已掉线"),
        (20002, "CloseStonePageExceeded") => (Info, "理智不足，结束作战"),
        (20002, "RecruitConfirm") => (Good, "已确认招募"),
        (20002, "RecruitNowConfirm") => (Info, "已使用加急许可"),
        (20002, "UnlockClues") => (Good, "已开启线索交流"),
        (20002, "SendClues") => (Detail, "已传递线索"),
        (20002, "VisitLimited" | "VisitNextBlack") => (Good, "访问好友完成"),
        (20002, "CollectCredit") => (Info, "领取信用"),
        (20002, "ReceiveAward") => (Info, "领取任务奖励"),
        _ => return None,
    };
    Some((level, text.into()))
}

// The result screen can be detected multiple times after a single BuyIt.
#[derive(Default)]
pub struct Shopping {
    pending: bool,
    count: usize,
}
impl Shopping {
    pub fn event(&mut self, id: i32, v: &Value) -> Option<Line> {
        if id != 20002 || v["taskchain"] != "Mall" {
            return None;
        }
        match v["details"]["task"].as_str()? {
            "CreditShop-BuyIt" => {
                self.pending = true;
                None
            }
            "CreditShop-Bought" if self.pending => {
                self.pending = false;
                self.count += 1;
                Some((Good, format!("已购买信用商品 · 共 {} 笔", self.count)))
            }
            "CreditShop-NoMoney" if self.pending => {
                self.pending = false;
                Some((Info, "信用不足，停止购买".into()))
            }
            _ => None,
        }
    }
}

pub fn is_mastery_selection(v: &Value) -> bool {
    v["taskchain"] == "OperProgress"
        && matches!(
            v["first"][0].as_str(),
            Some(
                "OperProgress@MasterySelectSkill1"
                    | "OperProgress@MasterySelectSkill2"
                    | "OperProgress@MasterySelectSkill3"
            )
        )
}

pub fn format_event(id: i32, v: &Value, label: Option<&str>) -> Option<Line> {
    let what = v["what"].as_str().unwrap_or_default();
    let d = &v["details"];
    let chain = || label.unwrap_or_else(|| task_name(v["taskchain"].as_str().unwrap_or_default()));
    let (level, mut message) = match id {
        0 => (Error, "MaaCore 内部错误".into()),
        1 => (Error, format!("MaaCore 初始化失败 {what}")),
        2 => connection(what, d)?,
        10000 => (Error, format!("{}失败", chain())),
        10001 => (Info, format!("任务开始 · {}", chain())),
        10002 => (Good, format!("任务完成 · {}", chain())),
        10004 => (Warn, format!("已停止 · {}", chain())),
        20000 => match what {
            "UnknownTask" => (Error, format!("资源中未定义任务 {}", list(&d["tasks"]))),
            "DepotTemplateLoadError" => {
                (Error, format!("仓库模板加载失败 {}", list(&d["item_ids"])))
            }
            "RecruitError" => (Error, "公招识别失败".into()),
            "" if is_mastery_selection(v) => (Warn, "未能进入专精确认页".into()),
            "" if v["subtask"] == "MaterialSynthesisTask" => (Warn, "材料合成任务未完成".into()),
            _ if v["subtask"] == "CreditShoppingTask" => (Warn, "本轮信用购买子任务未完成".into()),
            _ if v["first"][0] == "VisitBegin" => (Warn, "访问好友失败".into()),
            // A ProcessTask probe can fail normally, e.g. when looking for a full clue board.
            _ if v["subtask"] == "ProcessTask" && what.is_empty() => {
                match v["first"][0].as_str()? {
                    "InfrastTrainingCompleted2" => (Detail, "未检测到训练完成提示".into()),
                    "InfrastTrainingMasterybusy" => (Detail, "未检测到训练中提示".into()),
                    "OperProgress@MasterySelectSkillMaxAlready1"
                    | "OperProgress@MasterySelectSkillMaxAlready2"
                    | "OperProgress@MasterySelectSkillMaxAlready3" => {
                        (Detail, "未检测到技能专精已满标记".into())
                    }
                    "MiniGame@MaterialSynthesis@Start" => (Warn, "未能确认加工结果".into()),
                    "ShamareThumbnail" => (Detail, "贸易站未检测到巫恋头像".into()),
                    "DroneAssistTrade" => (Warn, "贸易站未识别到无人机加速入口，本次未加速".into()),
                    "UnlockClues" => (Detail, "未检测到可开启的线索交流".into()),
                    "EndOfClueExchange" => (Detail, "未检测到已结束的线索交流".into()),
                    "InfrastClueSelfFull" => (Detail, "没有检测到线索已满提示".into()),
                    "InfrastOperListTabSkillUnClicked" => {
                        (Detail, "未检测到待切换的基建技能页签".into())
                    }
                    "LastBattleStageName" => (Detail, "未识别到上次作战关卡名".into()),
                    "CreditShop-NoMoney" => (Detail, "未检测到信用不足提示".into()),
                    "Annihilation" => (Detail, "终端待办中未识别到剿灭入口".into()),
                    _ => (
                        Detail,
                        format!("{} · 未匹配 {}", chain(), list(&v["first"])),
                    ),
                }
            }
            _ => (
                Warn,
                format!(
                    "{} · {} 失败 {what}",
                    chain(),
                    v["subtask"].as_str().unwrap_or_default()
                ),
            ),
        },
        20001 | 20002 => process(id, d)?,
        20003 => extra(what, d)?,
        _ => return None,
    };
    if matches!(level, Warn | Error) {
        for cause in [&v["why"], &d["error"]] {
            if let Some(reason) = cause.as_str().filter(|s| !s.is_empty()) {
                message.push_str(&format!(" · {reason}"));
            }
        }
    }
    Some((level, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mastery_click_and_confirmation_are_distinct_from_max_level_probe() {
        let mut event = json!({"taskchain":"OperProgress","subtask":"ProcessTask",
            "first":["OperProgress@MasterySelectSkillMaxAlready2"]});
        assert!(!is_mastery_selection(&event));
        assert_eq!(format_event(20000, &event, None).unwrap().0, Detail);
        event["first"] = json!(["OperProgress@MasterySelectSkill2"]);
        event["details"] = json!({"task":"MasterySelectSkill2"});
        assert_eq!(
            format_event(20002, &event, None),
            Some((Info, "已点击二技能，等待专精确认页".into()))
        );
        event["details"] = json!({});
        assert_eq!(
            format_event(20000, &event, None),
            Some((Warn, "未能进入专精确认页".into()))
        );
    }

    #[test]
    fn mastery_start_and_completion_are_distinct() {
        let mut data = json!({"name":"陈","result":"Success","result_detail":"PrerequisiteTraining","skill_mastery":[0,0,2]});
        let (level, line) = extra("OperProgressDetail", &data).unwrap();
        assert_eq!(level, Info);
        assert!(line.contains("三技能 已启动专二训练"));
        data["result_detail"] = json!("AlreadySatisfied");
        assert_eq!(
            extra("OperProgressDetail", &data).unwrap().1,
            "陈 · 三技能 已达专二"
        );
    }

    #[test]
    fn employ_limit_reports_the_failed_action() {
        let event = json!({
            "what": "ExceededLimit",
            "details": {"task": "EmployLeaveConfirm", "exec_times": 3, "max_times": 3}
        });
        assert_eq!(
            format_event(20003, &event, None),
            Some((Warn, "应急助力 · 已点「确认离开」3 次，仍检测到按钮".into()))
        );
    }

    #[test]
    fn log_exploration_and_construction() {
        let event = json!({"details":{"task":"StartExplore","exec_times":5,"max_times":999999}});
        assert_eq!(
            format_event(20001, &event, None).unwrap().1,
            "开始探索 · 5 / 999999"
        );
        let event = json!({"what":"RoguelikeSettlement","details":{"game_pass":true,"score":677,"floor":5}});
        assert_eq!(
            format_event(20003, &event, None),
            Some((Good, "肉鸽通关 · 第 5 层 · 得分 677".into()))
        );
        let event = json!({"details":{"task":"RelaunchAnchor@RA@RA1-FinishConstruction"}});
        assert_eq!(
            format_event(20002, &event, None).unwrap().1,
            "RA-1 · 本轮建设完成"
        );
    }

    #[test]
    fn stage_drops_show_totals_and_increment() {
        let event = json!({"what":"StageDrops","details":{
            "stage":{"stageCode":"AP-5"}, "cur_times":6,
            "stats":[{"itemName":"采购凭证","quantity":147,"addQuantity":126}],
            "annihilation_weekly_process":[900,1800]
        }});
        let (level, text) = format_event(20003, &event, None).unwrap();
        assert_eq!(level, Good);
        for expected in ["AP-5", "采购凭证 × 147  (+126)", "6 次", "900 / 1800"] {
            assert!(text.contains(expected));
        }
    }

    #[test]
    fn reports_core_error_without_spurious_queue_completion() {
        let error = json!({"taskchain":"Fight","details":{"error":"GpuDeviceRemoved"}});
        let (level, message) = format_event(10000, &error, None).unwrap();
        assert_eq!(level, Error);
        assert!(message.contains("GpuDeviceRemoved"));
        assert_eq!(format_event(3, &error, None), None);
        assert_eq!(
            format_event(20001, &json!({"details":{"task":"LoadingIcon"}}), None),
            None
        );
    }

    #[test]
    fn purchases_follow_confirmations() {
        let mut shop = Shopping::default();
        let mut messages = vec![];
        for task in ["BuyIt", "Bought", "Bought", "BuyIt", "NoMoney", "NoMoney"] {
            let event =
                json!({"taskchain":"Mall", "details":{"task":format!("CreditShop-{task}")}});
            if let Some(line) = shop
                .event(20002, &event)
                .or_else(|| format_event(20002, &event, None))
            {
                messages.push(line);
            }
        }
        assert_eq!(
            messages,
            [
                (Good, "已购买信用商品 · 共 1 笔".into()),
                (Info, "信用不足，停止购买".into())
            ]
        );
    }

    #[test]
    fn recruit_and_infrast() {
        let start = json!({"taskchain":"Recruit"});
        assert_eq!(
            format_event(10001, &start, Some("公招识别")),
            Some((Info, "任务开始 · 公招识别".into()))
        );
        assert_eq!(
            format_event(10001, &start, None),
            Some((Info, "任务开始 · 自动公招".into()))
        );
        let tags =
            json!({"what":"RecruitResult","details":{"level":5,"result":[{"tags":["资深干员"]}]}});
        assert_eq!(
            format_event(20003, &tags, None),
            Some((Warn, "最佳组合保底 5 星  资深干员".into()))
        );
        let room = json!({"what":"EnterFacility","details":{"facility":"Mfg","index":1}});
        assert_eq!(
            format_event(20003, &room, None),
            Some((Info, "进入 制造站 02".into()))
        );
    }
}
