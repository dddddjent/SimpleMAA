mod catalog;
mod panel;
mod roster;
pub(crate) mod settlement;

use anyhow::{Result, ensure};
use catalog::{THEMES, modes};
pub(crate) use catalog::{max_difficulty, roles, squads};
pub(crate) use panel::team;
pub use panel::view;
pub use roster::Roster;
use serde_json::{Value, json};

pub fn params() -> Value {
    json!({
        "mode": 0,
        "theme": "BlackFlow",
        "difficulty": 1,
        "starts_count": 999999,
        "investment_enabled": true,
        "blackflow_strategy": "ending1",
        "investment_with_more_score": false,
        "investments_count": i32::MAX,
        "stop_when_investment_full": false,
        "squad": "指挥分队",
        "roles": "随心所欲",
        "core_char_list": [{"name": "维什戴尔", "use_support": false}],
        "stop_at_final_boss": false,
        "stop_at_max_level": false,
        "use_nonfriend_support": false,
        "refresh_trader_with_dice": false
    })
}

pub(crate) const ENDINGS: [(&str, &str); 3] = [
    ("ending1", "一结局 · 强制重启"),
    ("ending2", "二结局 · 维度重构"),
    ("ending3", "三结局 · 纠缠，调和"),
];

const ANIMALS: [(&str, &str); 4] = [
    ("swaddled_cat", "襁褓猫"),
    ("swaddled_dog", "襁褓狗"),
    ("swaddled_cerberus", "襁褓三头犬"),
    ("swaddled_feathered_serpent", "襁褓羽蛇"),
];
// 索引对应 blackflow_start_rewards 中的位，同时用于实托邦奖励排序。
const REWARDS: [(&str, &str); 12] = [
    ("unnumbered_item", "未编号物"),
    ("survey_advance", "调查预付款"),
    ("space_lease", "空间租赁"),
    ("regression_compensation", "退行补偿"),
    ("forest_ride", "林间代步"),
    ("nest_parasitism", "巢寄生"),
    ("pegasus", "襁褓天马"),
    ("hippogriff", "襁褓骏鹰"),
    ("dragon", "襁褓巨龙"),
    ("hydra", "襁褓九头蛇"),
    ("bai_ze", "襁褓白泽"),
    ("golden_crow", "襁褓金乌"),
];

pub fn summary(p: &Value) -> &'static str {
    THEMES.iter().find(|(id, _)| p["theme"] == *id).unwrap().1
}

fn mode(p: &Value) -> i32 {
    p["mode"].as_i64().unwrap() as i32
}

// 保留本任务中其他玩法的编辑值。构造原生任务时只取当前玩法使用的参数。
pub(crate) fn select(p: &Value, theme: &str, selected: i32) -> Value {
    let mut next = p.clone();
    let mode = if modes(theme).iter().any(|(n, _)| *n == selected) {
        selected
    } else {
        0
    };
    next["theme"] = json!(theme);
    next["mode"] = json!(mode);
    if next["difficulty"] != i32::MAX
        && next["difficulty"].as_i64().unwrap() > i64::from(max_difficulty(theme))
    {
        next["difficulty"] = json!(-1);
    }
    for key in ["squad", "collectible_mode_squad"] {
        if !squads(theme).iter().any(|s| next[key] == *s) {
            next[key] = json!("指挥分队");
        }
    }
    if !roles(theme).iter().any(|s| next["roles"] == *s) {
        next["roles"] = json!("稳扎稳打");
    }
    let fields = next.as_object_mut().unwrap();
    match mode {
        4 => {
            fields
                .entry("collectible_mode_start_list")
                .or_insert(json!({"hot_water":true, "hope":true}));
        }
        20001 => {
            fields.entry("find_playTime_target").or_insert(json!(1));
        }
        30001 => {
            fields
                .entry("blackflow_cultivation_target")
                .or_insert(json!(ANIMALS[0].0));
        }
        30003 => {
            fields.entry("blackflow_start_animals").or_insert(json!([]));
            fields.entry("blackflow_start_rewards").or_insert(json!(0));
            fields
                .entry("blackflow_start_reward_priority")
                .or_insert(json!(REWARDS.map(|r| r.0)));
            fields
                .entry("collectible_mode_roles")
                .or_insert_with(|| p["roles"].clone());
            fields
                .entry("collectible_mode_core_char_list")
                .or_insert_with(|| p["core_char_list"].clone());
        }
        _ => {}
    }
    next
}

fn can_promote(p: &Value) -> bool {
    matches!(p["theme"].as_str(), Some("Mizuki" | "Sami"))
        && matches!(
            p["squad"].as_str(),
            Some("突击战术分队" | "堡垒战术分队" | "远程战术分队" | "破坏战术分队")
        )
}

fn seed_enabled(p: &Value) -> bool {
    p["theme"] == "Sarkaz"
        && mode(p) == 1
        && matches!(p["squad"].as_str(), Some("点刺成锭分队" | "后勤分队"))
}

fn opening_rewards(theme: &str) -> Vec<(&'static str, &'static str)> {
    let mut items = vec![
        ("hot_water", "热水壶"),
        ("shield", "护盾"),
        ("ingot", "源石锭"),
        ("random", "随机藏品"),
    ];
    if theme != "JieGarden" {
        items.push(("hope", "希望"));
    }
    match theme {
        "Mizuki" => items.extend([("key", "钥匙"), ("dice", "骰子")]),
        "Sarkaz" => items.push(("ideas", "构想")),
        "JieGarden" => items.push(("ticket", "票券")),
        _ => {}
    }
    items
}

fn has_serpent(p: &Value) -> bool {
    p["blackflow_start_animals"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == ANIMALS[3].0)
}

pub fn validate(p: &Value) -> Result<()> {
    let theme = p["theme"].as_str().unwrap();
    ensure!(THEMES.iter().any(|(id, _)| *id == theme), "请选择肉鸽主题");
    ensure!(
        modes(theme).iter().any(|(id, _)| p["mode"] == *id),
        "当前主题不支持这一模式"
    );
    ensure!(
        p["starts_count"]
            .as_i64()
            .is_some_and(|n| (1..=i64::from(i32::MAX)).contains(&n)),
        "请填写正整数探索次数"
    );
    let difficulty = p["difficulty"].as_i64().unwrap();
    ensure!(
        (-1..=i64::from(max_difficulty(theme))).contains(&difficulty)
            || difficulty == i64::from(i32::MAX),
        "难度超出当前主题范围"
    );
    if mode(p) == 20001 {
        ensure!(
            matches!(p["find_playTime_target"].as_i64(), Some(1..=3)),
            "请选择常乐节点"
        );
    }
    if mode(p) == 30003 {
        let animals = p["blackflow_start_animals"].as_array().unwrap();
        ensure!(
            animals.len() <= 2
                && animals
                    .iter()
                    .all(|v| ANIMALS.iter().any(|(id, _)| v == id))
                && animals.iter().filter(|v| **v == ANIMALS[3].0).count() <= 1,
            "最多选择两只动物，羽蛇最多一只"
        );
        if p["blackflow_start_utopia"] == true {
            ensure!(
                difficulty == -1 || difficulty >= 6,
                "实托邦仅在 N6 及以上出现，请调整难度"
            );
            let order = p["blackflow_start_reward_priority"].as_array().unwrap();
            ensure!(
                !order.is_empty()
                    && order
                        .iter()
                        .enumerate()
                        .all(|(i, v)| REWARDS.iter().any(|r| *v == r.0) && !order[..i].contains(v)),
                "实托邦奖励优先级不能为空或重复"
            );
        }
    }
    Ok(())
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_str()
        .unwrap_or_default()
        .split(['；', ';', ',', '，', '、'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn apply_blackflow(p: &Value, out: &mut Value) {
    match mode(p) {
        0 if p["fast_flight"] == true => {
            out["squad"] = json!("特勤分队");
            out["roles"] = json!("稳扎稳打");
            out["core_char_list"] = json!([{"name":"机械师","use_support":false}]);
        }
        0 => out["blackflow_strategy"] = p["blackflow_strategy"].clone(),
        30001 => {
            out["blackflow_strategy"] = json!("baby_animal");
            out["blackflow_cultivation_target"] = p["blackflow_cultivation_target"].clone();
        }
        30003 => {
            out["blackflow_start_animals"] = p["blackflow_start_animals"].clone();
            let mask = if has_serpent(p) { 0xfff } else { 0x3f };
            out["blackflow_start_rewards"] =
                json!(p["blackflow_start_rewards"].as_u64().unwrap() & mask);
            out["collectible_mode_squad"] = p["collectible_mode_squad"].clone();
            if p["prep_flight"] == true {
                out["collectible_mode_squad"] = json!("特勤分队");
                out["collectible_mode_roles"] = json!("稳扎稳打");
                out["collectible_mode_core_char_list"] =
                    json!([{"name":"机械师","use_support":false}]);
            } else if p["separate_prep"] == true {
                out["collectible_mode_roles"] = p["collectible_mode_roles"].clone();
                out["collectible_mode_core_char_list"] =
                    p["collectible_mode_core_char_list"].clone();
            }
            if p["blackflow_start_utopia"] == true {
                out["blackflow_start_utopia"] = json!(true);
                out["blackflow_start_reward_priority"] =
                    p["blackflow_start_reward_priority"].clone();
            }
        }
        _ => {}
    }
    for key in ["blackflow_diagnostics", "blackflow_diagnostic_image_limit"] {
        if !p[key].is_null() {
            out[key] = p[key].clone();
        }
    }
}

pub fn native_params(p: &Value) -> Value {
    let theme = p["theme"].as_str().unwrap();
    let mode = mode(p);
    let invest = mode == 1 || p["investment_enabled"] == true;
    let mut out = json!({
        "theme":theme,"mode":mode,"starts_count":p["starts_count"],
        "investment_enabled":invest,
        "refresh_trader_with_dice":theme=="Mizuki" && p["refresh_trader_with_dice"]==true
    });
    if !matches!(mode, 6 | 7) {
        out["difficulty"] = p["difficulty"].clone();
    }
    if mode != 6 {
        for key in ["squad", "roles", "use_nonfriend_support", "core_char_list"] {
            out[key] = p[key].clone();
        }
    }
    if invest {
        out["investments_count"] = if p["investments_count"] == 0 {
            json!(i32::MAX)
        } else {
            p["investments_count"].clone()
        };
        out["stop_when_investment_full"] = p["stop_when_investment_full"].clone();
        out["investment_with_more_score"] =
            json!(mode == 1 && theme != "BlackFlow" && p["investment_with_more_score"] == true);
    }
    match mode {
        0 => {
            if theme != "Phantom" {
                out["stop_at_final_boss"] = p["stop_at_final_boss"].clone();
            }
            out["stop_at_max_level"] = p["stop_at_max_level"].clone();
        }
        1 if seed_enabled(p)
            && p["start_with_seed"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()) =>
        {
            out["start_with_seed"] = p["start_with_seed"].clone();
        }
        4 => {
            out["collectible_mode_squad"] = p["collectible_mode_squad"].clone();
            out["collectible_mode_shopping"] = json!(p["collectible_mode_shopping"] == true);
            let elite = can_promote(p) && p["start_with_elite_two"] == true;
            out["start_with_elite_two"] = json!(elite);
            out["only_start_with_elite_two"] =
                json!(elite && p["only_start_with_elite_two"] == true);
            for (id, _) in opening_rewards(theme) {
                out["collectible_mode_start_list"][id] =
                    json!(p["collectible_mode_start_list"][id] == true);
            }
        }
        6 => {
            out["monthly_squad_auto_iterate"] = json!(p["monthly_squad_auto_iterate"] == true);
            out["monthly_squad_check_comms"] = json!(p["monthly_squad_check_comms"] == true);
        }
        7 => {
            out["deep_exploration_auto_iterate"] = json!(p["deep_exploration_auto_iterate"] == true)
        }
        10001 => out["squad"] = json!("蓝图测绘分队"),
        20001 => out["find_playTime_target"] = p["find_playTime_target"].clone(),
        _ => {}
    }
    if theme == "BlackFlow" {
        apply_blackflow(p, &mut out);
    }
    if theme == "Sami" {
        out["use_foldartal"] = json!(p["use_foldartal"].as_bool().unwrap_or(mode != 5));
        let check = mode == 5 || p["check_collapsal_paradigms"] == true;
        out["check_collapsal_paradigms"] = json!(check);
        if check {
            out["double_check_collapsal_paradigms"] = json!(
                p["double_check_collapsal_paradigms"]
                    .as_bool()
                    .unwrap_or(mode == 5)
            );
            let goals = strings(&p["expected_collapsal_paradigms"]);
            if mode == 5 && !goals.is_empty() {
                out["expected_collapsal_paradigms"] = json!(goals);
            }
        }
        if p["first_floor_foldartal"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
        {
            out["first_floor_foldartal"] =
                json!(p["first_floor_foldartal"].as_str().unwrap().trim());
        }
        let list = strings(&p["start_foldartal_list"]);
        if mode == 4 && p["squad"] == "生活至上分队" && !list.is_empty() {
            out["start_foldartal_list"] = json!(list);
        }
    }
    out
}

#[cfg(test)]
pub fn presets() -> impl Iterator<Item = Value> {
    THEMES.into_iter().flat_map(|(theme, _)| {
        modes(theme)
            .iter()
            .map(move |(id, _)| select(&params(), theme, *id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_modes_render_and_use_only_active_options() {
        let roster = Roster::default();
        assert_eq!(presets().count(), 32);
        for p in presets() {
            validate(&p).unwrap();
            let _ = view(&p, &roster);
            let native = native_params(&p);
            assert_eq!(native["mode"], p["mode"]);
            assert_eq!(native["theme"], p["theme"]);
            assert!(native.get("delay_abort").is_none());
            assert_eq!(native.get("core_char_list").is_some(), mode(&p) != 6);
            assert_eq!(
                native.get("difficulty").is_some(),
                !matches!(mode(&p), 6 | 7)
            );
        }
        let mut p = select(&params(), "Sami", 4);
        p["squad"] = json!("突击战术分队");
        p["start_with_elite_two"] = json!(true);
        p["only_start_with_elite_two"] = json!(true);
        assert_eq!(native_params(&p)["only_start_with_elite_two"], true);
        let monthly = native_params(&select(&p, "Mizuki", 6));
        assert!(monthly.get("start_with_elite_two").is_none());
        assert!(monthly.get("collectible_mode_start_list").is_none());
        assert!(monthly.get("blackflow_strategy").is_none());
        let p = select(&params(), "Sarkaz", 10001);
        assert_eq!(native_params(&p)["squad"], "蓝图测绘分队");
        let mut p = select(&p, "JieGarden", 20001);
        p["find_playTime_target"] = json!(3);
        assert_eq!(native_params(&p)["find_playTime_target"], 3);
    }

    #[test]
    fn blackflow_preparation_and_reward_mask() {
        assert_eq!(params(), native_params(&params()));
        let mut p = select(&params(), "BlackFlow", 30003);
        p["blackflow_start_rewards"] = json!(65);
        p["prep_flight"] = json!(true);
        p["blackflow_start_utopia"] = json!(true);
        assert!(validate(&p).is_err());
        p["difficulty"] = json!(6);
        validate(&p).unwrap();
        let native = native_params(&p);
        assert_eq!(native["blackflow_start_rewards"], 1);
        assert_eq!(
            native["collectible_mode_core_char_list"][0]["name"],
            "机械师"
        );
        assert_eq!(native["core_char_list"][0]["name"], "维什戴尔");
        p["blackflow_start_animals"] = json!(["swaddled_feathered_serpent"]);
        assert_eq!(native_params(&p)["blackflow_start_rewards"], 65);
        p["blackflow_start_animals"] =
            json!(["swaddled_feathered_serpent", "swaddled_feathered_serpent"]);
        assert!(validate(&p).is_err());
    }

    #[test]
    fn blackflow_preset_and_limits() {
        let mut p = params();
        assert_eq!(p["starts_count"], 999999);
        assert_eq!(p["investments_count"], i32::MAX);
        assert_eq!(p["core_char_list"][0]["name"], "维什戴尔");
        validate(&p).unwrap();
        for difficulty in [-1, 0, 16, i32::MAX] {
            p["difficulty"] = json!(difficulty);
            validate(&p).unwrap();
        }
        p["difficulty"] = json!(17);
        assert!(validate(&p).is_err());
        p["difficulty"] = json!(1);
        p["starts_count"] = json!(0);
        assert!(validate(&p).is_err());
    }
}
