use super::*;
use crate::{
    Message,
    options::{Ui, choices, count, field, hint, input, number, section, toggle},
};
use iced::{
    Center, Fill,
    widget::{Column, button, checkbox, column, pick_list, row, space, text},
};

fn switch(p: &Value, key: &'static str, label: &'static str, default: bool) -> Ui<'static> {
    checkbox(p[key].as_bool().unwrap_or(default))
        .label(label)
        .size(16)
        .text_size(14)
        .on_toggle(move |yes| Message::Param(key, json!(yes)))
        .into()
}

fn string_field(
    p: &Value,
    key: &'static str,
    label: &'static str,
    placeholder: &str,
) -> Ui<'static> {
    field(
        label,
        input(placeholder, p[key].as_str().unwrap_or_default())
            .on_input(move |s| Message::Param(key, json!(s))),
    )
}

fn list(items: &'static [&'static str], p: &Value, key: &'static str) -> Ui<'static> {
    let selected = items.iter().copied().find(|item| p[key] == *item);
    pick_list(items, selected, move |s| Message::Param(key, json!(s)))
        .width(Fill)
        .padding([6, 8])
        .text_size(14)
        .into()
}

fn difficulty(p: &Value, theme: &str) -> Ui<'static> {
    let max = max_difficulty(theme);
    let labels = std::iter::once("当前难度".to_owned())
        .chain(std::iter::once(format!("最高已解锁难度 · 上限 N{max}")))
        .chain((0..=max).map(|n| format!("N{n}")))
        .collect::<Vec<_>>();
    let n = p["difficulty"].as_i64().unwrap() as i32;
    let position = match n {
        -1 => 0,
        i32::MAX => 1,
        _ => n as usize + 2,
    };
    let current = labels[position].clone();
    let values = labels.clone();
    field(
        "探索难度",
        pick_list(labels, Some(current), move |s| {
            let n = match values.iter().position(|v| *v == s).unwrap() {
                0 => -1,
                1 => i32::MAX,
                i => i as i32 - 2,
            };
            Message::Param("difficulty", json!(n))
        })
        .width(Fill)
        .padding([6, 8])
        .text_size(14),
    )
}

fn opening(p: &Value, theme: &str) -> Ui<'static> {
    let mut form = column![
        section("刷开局"),
        switch(p, "collectible_mode_shopping", "准备局允许购物", false)
    ]
    .spacing(9);
    if can_promote(p) {
        form = form.push(switch(
            p,
            "start_with_elite_two",
            "要求开局干员直升精二",
            false,
        ));
        if p["start_with_elite_two"] == true {
            form = form.push(switch(
                p,
                "only_start_with_elite_two",
                "只凹直升，忽略其他开局条件",
                false,
            ));
            if p["only_start_with_elite_two"] == true {
                return form.into();
            }
        }
    } else if matches!(theme, "Sami" | "Mizuki") {
        form = form.push(hint(
            "选择突击、堡垒、远程或破坏战术分队后，可设置开局直升精二。",
        ));
    }
    form = form.push(hint("期望的开局奖励"));
    for pair in opening_rewards(theme).chunks(2) {
        let mut line = row![].spacing(6);
        for &(key, label) in pair {
            let values = p["collectible_mode_start_list"].clone();
            line = line.push(
                checkbox(values[key] == true)
                    .label(label)
                    .width(Fill)
                    .size(16)
                    .text_size(14)
                    .on_toggle(move |yes| {
                        let mut next = values.clone();
                        next[key] = json!(yes);
                        Message::Param("collectible_mode_start_list", next)
                    }),
            );
        }
        form = form.push(line);
    }
    form.into()
}

fn sami(p: &Value) -> Ui<'static> {
    let collapse = mode(p) == 5;
    let mut form = column![
        section("密文板与坍缩范式"),
        switch(p, "use_foldartal", "使用密文板", !collapse),
        string_field(
            p,
            "first_floor_foldartal",
            "首层远见",
            "目标密文板，留空不限"
        ),
    ]
    .spacing(10);
    if mode(p) == 4 {
        if p["squad"] == "生活至上分队" {
            form = form
                .push(string_field(
                    p,
                    "start_foldartal_list",
                    "开局密文板",
                    "多个名称用分号隔开",
                ))
                .push(hint("需要同时获得所填的全部密文板。"));
        } else {
            form = form.push(hint("选择生活至上分队后，可指定开局密文板。"));
        }
    }
    if !collapse {
        form = form.push(switch(
            p,
            "check_collapsal_paradigms",
            "检测坍缩范式",
            false,
        ));
    }
    if collapse || p["check_collapsal_paradigms"] == true {
        form = form.push(switch(
            p,
            "double_check_collapsal_paradigms",
            "复查坍缩范式，防止漏检",
            collapse,
        ));
    }
    if collapse {
        form = form
            .push(string_field(
                p,
                "expected_collapsal_paradigms",
                "目标范式",
                "多个名称用分号隔开",
            ))
            .push(hint("留空时匹配目空一些、睁眼瞎、图像损坏或一抹黑。"));
    }
    form.into()
}

fn flight_tip() -> Ui<'static> {
    hint("快速飞三层使用特勤分队、稳扎稳打和满天赋机械师。关闭后恢复自选阵容。")
}

fn lineup<'a>(p: &'a Value, roster: &'a Roster, theme: &str, mode: i32) -> Ui<'a> {
    let mut form = Column::new().spacing(9);
    if mode == 6 {
        return form
            .push(section("月度小队"))
            .push(hint("使用游戏内小队预设的职业组和干员。"))
            .push(switch(
                p,
                "monthly_squad_auto_iterate",
                "自动切换月度小队",
                false,
            ))
            .push(switch(
                p,
                "monthly_squad_check_comms",
                "同时检查小队通讯解锁进度",
                false,
            ))
            .into();
    }
    if mode == 7 {
        form = form.push(switch(
            p,
            "deep_exploration_auto_iterate",
            "自动切换深入调查任务",
            false,
        ));
    }
    if theme == "BlackFlow" && mode == 0 {
        form = form.push(switch(p, "fast_flight", "机械师快速飞三层", false));
        if p["fast_flight"] == true {
            return form.push(flight_tip()).into();
        }
        form = form.push(field(
            "目标路线",
            choices(
                [
                    ENDINGS[0],
                    ENDINGS[1],
                    ENDINGS[2],
                    ("burn", "直达第三层后重开"),
                    ("burn_with_investment", "投资后直达第三层"),
                    ("investment", "最短路线前往商店"),
                ],
                p["blackflow_strategy"].as_str().unwrap(),
                |v| Message::Param("blackflow_strategy", json!(v)),
            ),
        ));
    }
    if mode == 30001 {
        form = form.push(field(
            "培育目标",
            choices(
                ANIMALS,
                p["blackflow_cultivation_target"].as_str().unwrap(),
                |v| Message::Param("blackflow_cultivation_target", json!(v)),
            ),
        ));
    }
    if mode == 20001 {
        form = form.push(field(
            "常乐节点",
            choices(
                [
                    (1, "令 · 掷地有声"),
                    (2, "黍 · 种因得果"),
                    (3, "年 · 三缺一"),
                ],
                p["find_playTime_target"].as_i64().unwrap(),
                |v| Message::Param("find_playTime_target", json!(v)),
            ),
        ));
    }
    if mode == 30003 {
        form = form.push(section("准备局")).push(switch(
            p,
            "prep_flight",
            "准备局用机械师快速飞三层",
            false,
        ));
        if p["prep_flight"] == true {
            form = form.push(flight_tip());
        } else {
            form = form
                .push(field(
                    "准备分队",
                    list(squads(theme), p, "collectible_mode_squad"),
                ))
                .push(switch(
                    p,
                    "separate_prep",
                    "单独设置准备局职业组和干员",
                    false,
                ));
            if p["separate_prep"] == true {
                form = form
                    .push(field(
                        "职业组",
                        list(roles(theme), p, "collectible_mode_roles"),
                    ))
                    .push(roster.view(p, "collectible_mode_core_char_list"));
            }
        }
    }
    form.push(team(p, roster, theme, mode)).into()
}

pub(crate) fn team<'a>(p: &Value, roster: &'a Roster, theme: &str, mode: i32) -> Ui<'a> {
    let mut form = column![section(if matches!(mode, 4 | 30003) {
        "目标局开局"
    } else {
        "开局配置"
    })]
    .spacing(9);
    if mode == 4 {
        form = form.push(field(
            "准备分队",
            list(squads(theme), p, "collectible_mode_squad"),
        ));
    }
    if mode == 10001 {
        form = form.push(hint("快速通过第一层使用蓝图测绘分队。"));
    } else {
        form = form.push(field("分队", list(squads(theme), p, "squad")));
    }
    if mode == 30003
        && p["blackflow_start_utopia"] != true
        && (p["prep_flight"] == true || p["separate_prep"] == true)
    {
        form = form.push(hint("本局停在选择支援页，开启实托邦后可配置目标局干员。"));
    } else {
        form = form
            .push(field("职业组", list(roles(theme), p, "roles")))
            .push(roster.view(p, "core_char_list"));
    }
    form.push(toggle(p, "use_nonfriend_support", "允许借用非好友助战"))
        .into()
}

fn reward_priority(p: &Value) -> Ui<'static> {
    let order = p["blackflow_start_reward_priority"].as_array().unwrap();
    let mut list = column![hint(
        "选卡顺序从上到下。即使准备局未指定羽蛇，也可能遇到蓝色奖励。"
    )]
    .spacing(3);
    for (i, id) in order.iter().enumerate() {
        let name = REWARDS.iter().find(|r| *id == r.0).unwrap().1;
        let move_to = |to: usize| {
            let mut items = order.clone();
            items.swap(i, to);
            Message::Param("blackflow_start_reward_priority", Value::Array(items))
        };
        let mut rest = order.clone();
        rest.remove(i);
        let action = |label: &'static str, msg: Option<Message>| {
            button(text(label).size(13))
                .padding([3, 5])
                .style(button::text)
                .on_press_maybe(msg)
        };
        list = list.push(
            row![
                text(format!("{}  {name}", i + 1)).size(14),
                space().width(Fill),
                action("上移", (i > 0).then(|| move_to(i - 1))),
                action("下移", (i + 1 < order.len()).then(|| move_to(i + 1))),
                action(
                    "移除",
                    (!rest.is_empty()).then_some(Message::Param(
                        "blackflow_start_reward_priority",
                        Value::Array(rest)
                    ))
                )
            ]
            .align_y(Center),
        );
    }
    let remaining = REWARDS
        .iter()
        .filter(|r| !order.iter().any(|v| *v == r.0))
        .map(|r| r.1)
        .collect::<Vec<_>>();
    if !remaining.is_empty() {
        let current = order.clone();
        list = list.push(
            pick_list(remaining, None::<&str>, move |name| {
                let mut next = current.clone();
                next.push(json!(REWARDS.iter().find(|r| r.1 == name).unwrap().0));
                Message::Param("blackflow_start_reward_priority", Value::Array(next))
            })
            .placeholder("添加奖励")
            .text_size(14)
            .width(Fill),
        );
    }
    list.into()
}

fn blackflow_start(p: &Value) -> Ui<'_> {
    let animals = p["blackflow_start_animals"].as_array().unwrap();
    let mut form = column![
        section("准备局培育目标"),
        hint("可选零至两只，羽蛇最多一只。不选时直接前往第三层。")
    ]
    .spacing(9);
    for (i, label) in ["第一只", "第二只"].into_iter().enumerate() {
        let mut options = vec!["不限"];
        options.extend(
            ANIMALS
                .iter()
                .filter(|a| {
                    a.0 != ANIMALS[3].0
                        || animals.iter().enumerate().all(|(j, v)| i == j || *v != a.0)
                })
                .map(|a| a.1),
        );
        let current = animals
            .get(i)
            .map_or("不限", |v| ANIMALS.iter().find(|a| *v == a.0).unwrap().1);
        form = form.push(field(
            label,
            pick_list(options, Some(current), move |name| {
                let mut next = animals.clone();
                if i < next.len() {
                    next.remove(i);
                }
                if let Some(a) = ANIMALS.iter().find(|a| a.1 == name) {
                    next.insert(i.min(next.len()), json!(a.0));
                }
                Message::Param("blackflow_start_animals", Value::Array(next))
            })
            .width(Fill)
            .padding([6, 8])
            .text_size(14),
        ));
        if animals.is_empty() {
            break;
        }
    }
    form = form.push(section("目标局支援奖励")).push(hint(
        "命中任意一项即可。留空表示不限，选择羽蛇后可指定蓝色奖励。",
    ));
    let mask = p["blackflow_start_rewards"].as_u64().unwrap();
    let count = if has_serpent(p) { 12 } else { 6 };
    for i in (0..count).step_by(2) {
        let item = |n: usize| {
            let bit = 1u64 << n;
            checkbox(mask & bit != 0)
                .label(REWARDS[n].1)
                .size(16)
                .text_size(14)
                .width(Fill)
                .on_toggle(move |v| {
                    Message::Param(
                        "blackflow_start_rewards",
                        json!(if v { mask | bit } else { mask & !bit }),
                    )
                })
        };
        form = form.push(row![item(i), item(i + 1)].spacing(5));
    }
    form = form.push(switch(
        p,
        "blackflow_start_utopia",
        "凹第一层实托邦（需 N6 及以上）",
        false,
    ));
    if p["blackflow_start_utopia"] == true {
        form = form.push(reward_priority(p));
    } else {
        form = form.push(hint("命中后停在选择支援页并保留本局。"));
    }
    form.into()
}

fn investment(p: &Value, theme: &str, mode: i32) -> Ui<'static> {
    let mut form = column![section("投资与停止条件")].spacing(10);
    if mode != 1 {
        form = form.push(toggle(p, "investment_enabled", "投资源石锭"));
    }
    if mode == 1 || p["investment_enabled"] == true {
        let quota = if p["investments_count"] == i32::MAX {
            Value::from(0)
        } else {
            p["investments_count"].clone()
        };
        form = form
            .push(field(
                "投资上限",
                count(&quota, "不限", |n| {
                    Message::Param("investments_count", json!(n))
                }),
            ))
            .push(toggle(p, "stop_when_investment_full", "储备源石锭满时停止"));
        if mode == 1 && theme != "BlackFlow" {
            form = form.push(toggle(p, "investment_with_more_score", "投资后继续购物"));
        }
        if seed_enabled(p) {
            form = form.push(string_field(p, "start_with_seed", "固定种子", "留空不使用"));
        } else if mode == 1 && theme == "Sarkaz" {
            form = form.push(hint("选择点刺成锭分队或后勤分队后，可指定种子。"));
        }
    }
    if theme == "Mizuki" {
        form = form.push(toggle(p, "refresh_trader_with_dice", "用骰子刷新商店"));
    }
    if mode == 0 {
        if theme != "Phantom" {
            form = form.push(toggle(p, "stop_at_final_boss", "在第五层首领战前停止"));
        }
        form = form.push(toggle(p, "stop_at_max_level", "满级后停止"));
    }
    form.push(switch(p, "delay_abort", "手动停止时等当前战斗结束", false))
        .into()
}

pub fn view<'a>(p: &'a Value, roster: &'a Roster) -> Ui<'a> {
    let theme = p["theme"].as_str().unwrap();
    let m = mode(p);
    let available = modes(theme);
    let labels = available.iter().map(|item| item.1).collect::<Vec<_>>();
    let selected = available.iter().find(|item| item.0 == m).unwrap().1;
    let mode_picker = pick_list(labels, Some(selected), move |s| {
        let id = available.iter().find(|item| item.1 == s).unwrap().0;
        Message::TaskParams(select(p, theme, id))
    })
    .text_size(14)
    .padding([6, 8])
    .width(Fill);
    let mut form = column![
        field(
            "肉鸽主题",
            choices(THEMES, theme, move |id| Message::TaskParams(select(
                p, id, m
            )))
        ),
        field("运行模式", mode_picker)
    ]
    .spacing(10);
    if !matches!(m, 6 | 7) {
        form = form.push(difficulty(p, theme));
    }
    form = form
        .push(number(p, "starts_count", "探索次数", "填写次数"))
        .push(lineup(p, roster, theme, m));
    if m == 4 {
        form = form.push(opening(p, theme));
    }
    if m == 30003 {
        form = form.push(blackflow_start(p));
    }
    if theme == "Sami" {
        form = form.push(sami(p));
    }
    form = form.push(investment(p, theme, m));
    if theme == "BlackFlow" {
        let level = p["blackflow_diagnostics"].as_str().unwrap_or("normal");
        form = form.push(section("诊断")).push(field(
            "日志详度",
            choices(
                [("normal", "常规"), ("detailed", "详细"), ("full", "完整")],
                level,
                |v| Message::Param("blackflow_diagnostics", json!(v)),
            ),
        ));
        let limit = json!(p["blackflow_diagnostic_image_limit"].as_u64().unwrap_or(3));
        form = form.push(field(
            "诊断图像上限",
            count(&limit, "0", |n| {
                Message::Param("blackflow_diagnostic_image_limit", json!(n.min(100)))
            }),
        ));
    }
    form.into()
}
