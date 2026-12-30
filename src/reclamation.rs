use crate::Message;
use crate::options::{Ui, choices, field, hint, input, number, section, toggle};
use anyhow::{Result, bail, ensure};
use iced::{
    color,
    widget::{column, text},
};
use serde_json::{Value, json};

// ReclamationConfig.h assigns RA-15 the second code and RA-4 the third.
const ANCHOR: &str = "RelaunchAnchor";
const TALES: &str = "Tales";
const RA1: i64 = 16;
const RA4: i64 = 48;
const RA15: i64 = 32;
const NO_SAVE: i64 = 0;
const IN_SAVE: i64 = 1;

pub(crate) fn preset(mode: i64) -> Value {
    match mode {
        RA1 | RA4 | RA15 => json!({"theme": ANCHOR, "mode": mode}),
        NO_SAVE => json!({"theme": TALES, "mode": mode, "clear_store": false}),
        IN_SAVE => json!({
            "theme": TALES, "mode": mode, "tools_to_craft": ["荧光棒"],
            "increment_mode": 0, "num_craft_batches": 16
        }),
        _ => unreachable!(),
    }
}

pub fn summary(p: &Value) -> &'static str {
    match (p["theme"].as_str(), p["mode"].as_i64()) {
        (Some(ANCHOR), Some(RA1)) => "RA-1",
        (Some(ANCHOR), Some(RA4)) => "RA-4",
        (Some(ANCHOR), Some(RA15)) => "RA-15",
        (Some(TALES), Some(NO_SAVE)) => "无存档",
        (Some(TALES), Some(IN_SAVE)) => "有存档",
        _ => "模式无效",
    }
}

pub fn validate(p: &Value) -> Result<()> {
    match (p["theme"].as_str(), p["mode"].as_i64()) {
        (Some(ANCHOR), Some(RA1 | RA4 | RA15)) => {}
        (Some(TALES), Some(NO_SAVE)) => {
            ensure!(p["clear_store"].is_boolean(), "请指定是否清空生息演算商店");
        }
        (Some(TALES), Some(IN_SAVE)) => {
            ensure!(
                p["tools_to_craft"]
                    .as_array()
                    .is_some_and(|tools| tools.iter().all(Value::is_string)),
                "请检查支援道具名称"
            );
            ensure!(
                matches!(p["increment_mode"].as_i64(), Some(0 | 1)),
                "请选择连点或长按"
            );
            ensure!(
                p["num_craft_batches"]
                    .as_u64()
                    .is_some_and(|n| n <= i32::MAX as u64),
                "单次组装轮数应为非负整数，最多 2147483647 轮"
            );
        }
        _ => bail!("生息演算的主题与模式不匹配"),
    }
    Ok(())
}

pub fn native_params(p: &Value) -> Value {
    let mut out = json!({"theme": p["theme"], "mode": p["mode"]});
    if p["theme"] == TALES {
        match p["mode"].as_i64().unwrap() {
            NO_SAVE => out["clear_store"] = p["clear_store"].clone(),
            IN_SAVE => {
                // ReclamationCraftTaskPlugin requires an array even if no tools are selected.
                out["tools_to_craft"] = Value::Array(
                    p["tools_to_craft"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().trim())
                        .filter(|s| !s.is_empty())
                        .map(Value::from)
                        .collect(),
                );
                out["increment_mode"] = p["increment_mode"].clone();
                out["num_craft_batches"] = p["num_craft_batches"].clone();
            }
            _ => unreachable!(),
        }
    }
    out
}

fn anchor(p: &Value, mode: i64) -> Ui<'_> {
    let stage = choices(
        [
            (RA1, "RA-1 · 交付资源"),
            (RA4, "RA-4 · 击败首领"),
            (RA15, "RA-15 · 击杀 60 名敌人"),
        ],
        mode,
        |m| Message::TaskParams(preset(m)),
    );
    let mut form = column![
        field("关卡", stage),
        section("启动前"),
        text(format!(
            "先通关 {0}，再从大地图打开 {0}。右下角出现「开启建设」后启动任务。",
            summary(p)
        ))
        .size(14),
    ]
    .spacing(11);
    form = match mode {
        RA1 => form.push(hint("无干员要求。自动循环精耕细作、建设、交付资源和结算。")),
        RA4 => form
            .push(text("解锁「筹划经营」，游戏和模拟器均设为 60 帧。").size(14))
            .push(hint("先选 5 名费用低于维什戴尔的干员，第 6 位选维什戴尔。确认招募后放弃本次建设。"))
            .push(hint("若借助战，请确保维什戴尔在狙击助战首页。按上述顺序用助战配队，退出后前 5 位应有人，第 6 位留空。")),
        RA15 => form
            .push(text("用圣聆初雪完成 60 次击杀。").size(14))
            .push(hint("自有干员先选 5 名先锋，最后选圣聆初雪放在第 6 位。保存编队后退出关卡。"))
            .push(hint("若借助战，请确保圣聆初雪在术师助战首页。")),
        _ => return hint("请选择重启锚点关卡。"),
    };
    form.push(hint("若已解锁开局额外携带物品的科技，请先移除提供额外物品的设施，例如食品供给站、饮品供给站和兽栏。"))
        .push(hint("任务会反复运行，点击「停止任务」结束。"))
        .into()
}

fn crafting(p: &Value) -> Ui<'_> {
    let tools = p["tools_to_craft"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("；");
    let names = input("留空不组装", &tools).on_input(|s| {
        Message::Param(
            "tools_to_craft",
            json!(s.split(['；', ';']).collect::<Vec<_>>()),
        )
    });
    column![
        section("组装支援道具"),
        field("道具名称", names),
        hint("按顺序组装，可填名称关键词。多种道具用分号隔开。"),
        field(
            "增加方式",
            choices(
                [(0, "连点"), (1, "长按")],
                p["increment_mode"].as_i64().unwrap(),
                |v| Message::Param("increment_mode", json!(v)),
            )
        ),
        number(p, "num_craft_batches", "每种最多轮数", "0 轮，不组装"),
        hint("每轮最多 99 件。可组装数量正好是 99 的倍数时可能卡住，建议存档前先消耗一些材料。"),
        section("启动前"),
        text("在结算后的第一天启动，确保接下来三天没有敌袭进入驻扎地。").size(14),
        hint("先打开能看到驻扎地的大地图。任务会组装道具并反复读档刷取生息点数。")
    ]
    .spacing(11)
    .into()
}

fn tales(p: &Value, mode: i64) -> Ui<'_> {
    let mode_picker = choices(
        [
            (IN_SAVE, "有存档 · 组装道具"),
            (NO_SAVE, "无存档 · 反复开局"),
        ],
        mode,
        move |next| {
            Message::TaskParams(if next == mode {
                p.clone()
            } else {
                preset(next)
            })
        },
    );
    let details: Ui<'_> = match mode {
        IN_SAVE => crafting(p),
        NO_SAVE => column![
            text("无存档模式会清除演算进度。已有存档时请勿启动。")
                .size(14)
                .color(color!(0xffbc77)),
            hint("请确认没有存档，并清空生息演算编队。从右下角有「开始演算」的主界面启动。"),
            hint("反复进出关卡，刷满生息点数后结束。"),
            section("点数刷满后"),
            toggle(p, "clear_store", "清空生息演算商店"),
            text("勾选后会自动花费代币购买商店商品，直到售罄或代币不足。")
                .size(13)
                .color(color!(0xffbc77)),
        ]
        .spacing(11)
        .into(),
        _ => hint("请选择沙洲遗闻模式。"),
    };
    column![field("模式", mode_picker), details]
        .spacing(12)
        .into()
}

pub fn view(p: &Value) -> Ui<'_> {
    let theme = p["theme"].as_str().unwrap();
    let mode = p["mode"].as_i64().unwrap();
    let picker = choices(
        [(ANCHOR, "重启锚点"), (TALES, "沙洲遗闻")],
        theme,
        move |next| {
            Message::TaskParams(if next == theme {
                p.clone()
            } else if next == ANCHOR {
                preset(RA1)
            } else {
                preset(IN_SAVE)
            })
        },
    );
    let details = match theme {
        ANCHOR => anchor(p, mode),
        TALES => tales(p, mode),
        _ => hint("此主题已关闭或不受支持。请选择其他主题。"),
    };
    column![field("演算主题", picker), details]
        .spacing(12)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_modes_and_stale_options() {
        for mode in [RA1, RA4, RA15, NO_SAVE, IN_SAVE] {
            let original = preset(mode);
            let mut p = original.clone();
            p["unused"] = json!(true);
            validate(&p).unwrap();
            let _ = view(&p);
            assert_eq!(native_params(&p), original);
        }
        assert_eq!(summary(&preset(32)), "RA-15");
        assert_eq!(summary(&preset(48)), "RA-4");
        assert_eq!(preset(NO_SAVE)["clear_store"], false);
        assert!(validate(&json!({"theme":"RelaunchAnchor","mode":0})).is_err());
        assert!(validate(&json!({"theme":"Fire","mode":1})).is_err());
    }

    #[test]
    fn crafting_is_separate_from_shop() {
        let mut p = preset(IN_SAVE);
        p["tools_to_craft"] = json!(["荧光棒", " 发电机 ", ""]);
        p["clear_store"] = json!(true);
        let native = native_params(&p);
        assert_eq!(native["tools_to_craft"], json!(["荧光棒", "发电机"]));
        assert!(native.get("clear_store").is_none());
        p["mode"] = json!(NO_SAVE);
        assert_eq!(
            native_params(&p),
            json!({"theme": TALES, "mode": NO_SAVE, "clear_store": true})
        );
        p["mode"] = json!(IN_SAVE);
        p["increment_mode"] = json!(2);
        assert!(validate(&p).is_err());
    }
}
