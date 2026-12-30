use crate::config::{Kind, ROOMS, STAGES, Task};
use crate::ui::{BLUE, MUTED};
use crate::{App, Message};
use iced::widget::{
    Column, TextInput, button, checkbox, column, pick_list, row, rule, slider, space, text,
    text_input,
};
use iced::{Center, Element, Fill};
use serde_json::{Value, json};

type Ui<'a> = Element<'a, Message>;

fn section(label: &str) -> Ui<'_> {
    row![text(label).size(14).color(BLUE), rule::horizontal(1)]
        .spacing(10)
        .align_y(Center)
        .into()
}

fn hint(label: &str) -> Ui<'_> {
    text(label).size(13).color(MUTED).into()
}

fn field<'a>(label: &'a str, control: impl Into<Ui<'a>>) -> Ui<'a> {
    row![text(label).size(14).width(95), control.into()]
        .spacing(6)
        .align_y(Center)
        .into()
}

pub fn input<'a>(placeholder: &str, value: &str) -> TextInput<'a, Message> {
    text_input(placeholder, value).size(14).padding([7, 9])
}

pub fn count<'a>(
    value: &Value,
    zero: &str,
    change: impl Fn(i32) -> Message + 'a,
) -> TextInput<'a, Message> {
    let n = value.as_i64().unwrap() as i32;
    let digits = if n == 0 { String::new() } else { n.to_string() };
    input(zero, &digits).on_input(move |s| {
        if s.is_empty() {
            change(0)
        } else {
            change(s.parse().ok().filter(|v| *v >= 0).unwrap_or(n))
        }
    })
}

fn number(p: &Value, key: &'static str, label: &'static str, zero: &str) -> Ui<'static> {
    field(
        label,
        count(&p[key], zero, move |n| Message::Param(key, json!(n))),
    )
}

fn toggle(p: &Value, key: &'static str, label: &'static str) -> Ui<'static> {
    checkbox(p[key].as_bool().unwrap())
        .label(label)
        .size(17)
        .text_size(14)
        .on_toggle(move |v| Message::Param(key, json!(v)))
        .into()
}

fn choices<'a, T: Copy + PartialEq + 'a, const N: usize>(
    options: [(T, &'static str); N],
    current: T,
    change: impl Fn(T) -> Message + 'a,
) -> Ui<'a> {
    let selected = options
        .iter()
        .find(|(id, _)| *id == current)
        .map(|option| option.1);
    pick_list(options.map(|option| option.1), selected, move |label| {
        change(options.iter().find(|(_, s)| *s == label).unwrap().0)
    })
    .placeholder("选择预设")
    .text_size(14)
    .padding([7, 9])
    .width(Fill)
    .into()
}

fn base(p: &Value) -> Ui<'_> {
    let drones = choices(
        [
            ("_NotUse", "不使用"),
            ("Money", "龙门币"),
            ("SyntheticJade", "合成玉"),
            ("CombatRecord", "作战记录"),
            ("PureGold", "赤金"),
            ("OriginStone", "源石碎片"),
            ("Chip", "芯片组"),
        ],
        p["drones"].as_str().unwrap(),
        |v| Message::Param("drones", json!(v)),
    );
    let percent = (p["threshold"].as_f64().unwrap() * 100.).round() as u8;
    let mood = row![
        slider(0..=100, percent, |v| Message::Param(
            "threshold",
            json!(f64::from(v) / 100.)
        )),
        text(format!("{percent}%")).size(14).width(43)
    ]
    .spacing(8)
    .align_y(Center);
    let rooms = p["facility"].as_array().unwrap();
    let mut form = column![
        field("无人机", drones),
        field("心情阈值", mood),
        section("换班设施")
    ]
    .spacing(11);
    for group in ROOMS.chunks(3) {
        let mut line = row![].spacing(4);
        for &(id, label) in group {
            line = line.push(
                checkbox(rooms.iter().any(|v| v == id))
                    .size(16)
                    .text_size(13)
                    .label(label)
                    .width(Fill)
                    .spacing(5)
                    .on_toggle(move |on| {
                        let selected: Vec<_> = ROOMS
                            .iter()
                            .map(|r| r.0)
                            .filter(|&room| {
                                if room == id {
                                    on
                                } else {
                                    rooms.iter().any(|v| v == room)
                                }
                            })
                            .collect();
                        Message::Param("facility", json!(selected))
                    }),
            );
        }
        if group.len() == 2 {
            line = line.push(space().width(Fill));
        }
        form = form.push(line);
    }
    form.push(section("宿舍与生产"))
        .push(toggle(p, "dorm_notstationed_enabled", "宿舍筛选未进驻干员"))
        .push(toggle(p, "dorm_trust_enabled", "宿舍填充低信赖干员"))
        .push(toggle(p, "replenish", "自动补充源石碎片"))
        .push(toggle(p, "continue_training", "继续技能专精"))
        .push(section("会客室"))
        .push(toggle(p, "reception_message_board", "领取留言板奖励"))
        .push(toggle(p, "reception_clue_exchange", "开启线索交流"))
        .push(toggle(p, "reception_send_clue", "赠送线索"))
        .into()
}

fn fight<'a>(p: &'a Value, app: &'a App) -> Ui<'a> {
    let stage = p["stage"].as_str().unwrap();
    const CUSTOM: &str = "自定义关卡";
    let selected = if p["custom_stage"] == true {
        CUSTOM
    } else {
        STAGES.iter().find(|s| s.0 == stage).map_or(CUSTOM, |s| s.1)
    };
    let mut labels = STAGES.map(|s| s.1).to_vec();
    labels.push(CUSTOM);
    let preset = pick_list(labels, Some(selected), |name| {
        Message::Stage(STAGES.iter().find(|s| s.1 == name).map(|s| s.0))
    })
    .text_size(14)
    .padding([7, 9])
    .width(Fill);
    let mut form = column![field("作战关卡", preset)].spacing(11);
    if selected == CUSTOM {
        form = form.push(field(
            "关卡编号",
            input("输入关卡代号", stage).on_input(|s| Message::Param("stage", json!(s.trim()))),
        ));
    } else if stage.ends_with("Annihilation") {
        form = form.push(hint("从终端待办进入剿灭。本周奖励已满时，待办入口会消失。"));
    } else if stage.is_empty() {
        form = form.push(hint("使用游戏内当前或上次作战的关卡。"));
    }
    let series = choices(
        [
            (-1, "保持游戏设置"),
            (0, "自动"),
            (1, "1 次"),
            (2, "2 次"),
            (3, "3 次"),
            (4, "4 次"),
            (5, "5 次"),
            (6, "6 次"),
            (7, "7 次"),
            (8, "8 次"),
            (9, "9 次"),
            (10, "10 次"),
        ],
        p["series"].as_i64().unwrap(),
        |n| Message::Param("series", json!(n)),
    );
    form.push(
        column![
            field("代理倍率", series),
            number(p, "times", "作战次数", "不限"),
            section("理智恢复"),
            number(p, "medicine", "理智药上限", "不使用"),
            number(p, "medicine_expire_days", "临期药天数", "不使用"),
            hint("临期药在指定天数内不限量使用。"),
            section("指定掉落"),
            field(
                "目标物品",
                row![
                    app.item_picker(&p["drop_id"], |id| Message::Param("drop_id", json!(id))),
                    button(text("清除").size(13))
                        .style(button::text)
                        .on_press(Message::Param("drop_id", json!("")))
                ]
                .spacing(4)
                .align_y(Center)
            ),
        ]
        .spacing(11),
    )
    .push(number(p, "drop_count", "目标数量", "不限"))
    .into()
}

fn edit_plans(plans: &[Value], edit: impl FnOnce(&mut Vec<Value>)) -> Message {
    let mut values = plans.to_vec();
    edit(&mut values);
    Message::Param("plans", Value::Array(values))
}

fn plans(p: &Value) -> Ui<'_> {
    let plans = p["plans"].as_array().unwrap();
    let mut form = Column::new().spacing(10);
    form = form.push(hint("按顺序培养干员，会消耗养成材料。空计划将跳过。"));
    for (i, plan) in plans.iter().enumerate() {
        let label = "培养计划";
        let action = |label: &'static str| {
            button(text(label).size(13))
                .padding([3, 5])
                .style(button::text)
        };
        let mut actions = row![
            text(format!("{:02}   {label}", i + 1)).size(14),
            space().width(Fill)
        ]
        .spacing(2)
        .align_y(Center);
        if i > 0 {
            actions = actions.push(
                action("上移").on_press_with(move || edit_plans(plans, |v| v.swap(i, i - 1))),
            );
        }
        if i + 1 < plans.len() {
            actions = actions.push(
                action("下移").on_press_with(move || edit_plans(plans, |v| v.swap(i, i + 1))),
            );
        }
        form = form
            .push(rule::horizontal(1))
            .push(actions.push(action("删除").on_press_with(move || {
                edit_plans(plans, |v| {
                    v.remove(i);
                })
            })));
        let set = move |key: &'static str, value: Value| edit_plans(plans, |v| v[i][key] = value);
        form = form
            .push(
                input("干员名称", plan["name"].as_str().unwrap())
                    .on_input(move |s| set("name", json!(s))),
            )
            .push(
                row![
                    choices(
                        [(0, "不精英化"), (1, "精英一"), (2, "精英二")],
                        plan["elite"].as_i64().unwrap(),
                        move |n| set("elite", json!(n))
                    ),
                    choices(
                        [
                            (0, "不升技能"),
                            (2, "技能 2 级"),
                            (3, "技能 3 级"),
                            (4, "技能 4 级"),
                            (5, "技能 5 级"),
                            (6, "技能 6 级"),
                            (7, "技能 7 级")
                        ],
                        plan["skill_level"].as_i64().unwrap(),
                        move |n| set("skill_level", json!(n))
                    )
                ]
                .spacing(8),
            );
    }
    form.push(
        button(text("＋ 添加计划").size(14))
            .padding([6, 10])
            .style(button::subtle)
            .on_press_with(move || {
                edit_plans(plans, |v| {
                    v.push(json!({"name":"","elite":0,"skill_level":0}))
                })
            }),
    )
    .into()
}

fn roguelike(p: &Value) -> Ui<'_> {
    let difficulty = choices(
        [
            (-1, "当前难度"),
            (i64::from(i32::MAX), "最高已解锁难度"),
            (0, "N0"),
            (1, "N1"),
            (2, "N2"),
            (3, "N3"),
            (4, "N4"),
            (5, "N5"),
            (6, "N6"),
            (7, "N7"),
            (8, "N8"),
            (9, "N9"),
            (10, "N10"),
            (11, "N11"),
            (12, "N12"),
            (13, "N13"),
            (14, "N14"),
            (15, "N15"),
            (16, "N16"),
        ],
        p["difficulty"].as_i64().unwrap(),
        |n| Message::Param("difficulty", json!(n)),
    );
    let mut form = column![
        section("黑流树海 · 刷等级"),
        field("目标结局", text("一结局 · 强制重启").size(14)),
        field("探索难度", difficulty),
        number(p, "starts_count", "探索次数", "填写次数"),
        hint("每次开始探索计一次。默认 999999 次，可随时手动停止。"),
        section("开局配置"),
        field("分队", text(p["squad"].as_str().unwrap()).size(14)),
        field("职业组", text(p["roles"].as_str().unwrap()).size(14)),
        field(
            "首发干员",
            text(p["core_char_list"][0]["name"].as_str().unwrap()).size(14)
        ),
        section("投资与停止条件"),
        toggle(p, "investment_enabled", "投资源石锭"),
    ]
    .spacing(11);
    if p["investment_enabled"] == true {
        form = form.push(toggle(
            p,
            "stop_when_investment_full",
            "储备源石锭达到上限时停止",
        ));
    }
    form.push(toggle(p, "stop_at_final_boss", "在第五层首领战前停止"))
        .push(toggle(p, "stop_at_max_level", "满级后停止"))
        .into()
}

fn recruit(p: &Value) -> Ui<'_> {
    let confirm = p["confirm"].as_array().unwrap();
    let mut stars = row![].spacing(10);
    for rank in [3, 4, 5, 6] {
        stars = stars.push(
            checkbox(confirm.contains(&json!(rank)))
                .label(format!("{rank} 星"))
                .size(16)
                .text_size(14)
                .width(Fill)
                .spacing(5)
                .on_toggle(move |yes| {
                    let mut list = confirm.clone();
                    if yes {
                        list.push(json!(rank));
                    } else {
                        list.retain(|n| *n != rank);
                    }
                    Message::Param("confirm", Value::Array(list))
                }),
        );
    }
    column![
        number(p, "times", "招募次数", "填写次数"),
        toggle(p, "refresh", "刷新三星标签"),
        toggle(p, "force_refresh", "无招聘许可时继续刷新"),
        toggle(p, "expedite", "使用加急许可"),
        section("自动确认"),
        stars,
        hint("默认仅确认三星和四星，招募时长为 9 小时。")
    ]
    .spacing(12)
    .into()
}

pub fn view<'a>(task: &'a Task, app: &'a App) -> Ui<'a> {
    let p = &task.params;
    let settings: Ui<'a> = match task.kind {
        Kind::Spacer => return hint("分隔行只用于整理队列。选中后可以移动、复制或删除。"),
        Kind::StartUp => column![
            toggle(p, "start_game_enabled", "自动启动明日方舟"),
            hint("国服官服 · 请先启动设备，可在设置中测试连接。"),
        ]
        .spacing(10)
        .into(),
        Kind::Infrast => base(p),
        Kind::Fight => fight(p, app),
        Kind::OperProgress => plans(p),
        Kind::DepotMaintain => return app.depot_view(task),
        Kind::Roguelike => roguelike(p),
        Kind::Reclamation => column![
            section("重启锚点 · RA-1"),
            text("先通关 RA-1，再从大地图打开关卡。看到右下角的「开启建设」后启动任务。").size(14),
            hint("自动循环精耕细作、建设、交付资源和结算，点「停止任务」结束。"),
            hint("如已解锁开局额外携带物品的科技，请先移除基地里提供额外物品的设施。")
        ]
        .spacing(12)
        .into(),
        Kind::Recruit => recruit(p),
        Kind::Mall => column![
            toggle(p, "visit_friends", "访问好友基建"),
            toggle(p, "credit_fight", "借助战完成一次 OF-1"),
            toggle(p, "shopping", "购买信用商店商品"),
            section("购买偏好"),
            toggle(p, "only_buy_discount", "只购买打折商品"),
            toggle(p, "reserve_max_credit", "保留 300 信用"),
            hint("优先购买"),
            input("商品名称", p["buy_first"].as_str().unwrap())
                .on_input(|s| Message::Param("buy_first", json!(s))),
            hint("黑名单"),
            input("商品名称", p["blacklist"].as_str().unwrap())
                .on_input(|s| Message::Param("blacklist", json!(s))),
            hint("按国服中文商品名匹配，可用关键词，以分号隔开。另排除讯使、嘉维尔和坚雷。")
        ]
        .spacing(11)
        .into(),
        Kind::Award => column![
            toggle(p, "award", "每日和每周任务奖励"),
            toggle(p, "mail", "领取全部邮件"),
            section("限时活动"),
            toggle(p, "recruit", "使用限定池每日免费单抽"),
            toggle(p, "orundum", "幸运墙合成玉"),
            toggle(p, "mining", "限时开采许可"),
            toggle(p, "specialaccess", "周年赠送月卡奖励"),
            toggle(p, "signinevent", "限时签到奖励")
        ]
        .spacing(12)
        .into(),
        Kind::UserDataUpdate => column![
            field(
                "更新频率",
                pick_list(
                    ["每次", "每天", "每周"],
                    p["interval"].as_str(),
                    |s| Message::Param("interval", json!(s))
                )
                .text_size(14)
                .width(Fill)
            ),
            toggle(p, "oper_box", "识别干员"),
            toggle(p, "depot", "识别仓库")
        ]
        .spacing(12)
        .into(),
    };
    column![
        field(
            "任务名称",
            input(task.kind.label(), &task.name).on_input(Message::Rename)
        ),
        rule::horizontal(1),
        settings
    ]
    .spacing(14)
    .width(Fill)
    .into()
}
