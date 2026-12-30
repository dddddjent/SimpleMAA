use crate::{
    App, Level, Message,
    config::{Task, data_dir},
    options::{count, input},
    runner::Items,
    ui::{BLUE, MUTED},
};
use iced::{
    Center, Color, Element, Fill, color,
    widget::{button, checkbox, column, combo_box, row, rule, space, text},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt, fs};

type Ui<'a> = Element<'a, Message>;
const ENOUGH: Color = color!(0x85e3ad);
const SHORT: Color = color!(0xffc477);

#[derive(Clone, Debug)]
pub enum Edit {
    Add,
    Remove(usize),
    Move(usize, usize),
    Set(usize, &'static str, Value),
}

#[derive(Clone)]
struct Item {
    id: String,
    name: String,
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

#[derive(Deserialize)]
struct Snapshot {
    day: String,
    data: BTreeMap<String, i64>,
}

#[derive(Default)]
pub struct Panel {
    snapshot: Option<Snapshot>,
    choices: combo_box::State<Item>,
    pub show_all: bool,
    pub expanded: Option<usize>,
}

impl Panel {
    pub fn set_choices(&mut self, items: &Items) {
        self.choices = combo_box::State::new(
            items
                .iter()
                .map(|(id, name)| Item {
                    id: id.clone(),
                    name: name.clone(),
                })
                .collect(),
        );
    }

    pub fn edit(&mut self, params: &mut Value, change: Edit) {
        let plans = params["plans"].as_array_mut().unwrap();
        match change {
            Edit::Add => {
                self.expanded = Some(plans.len());
                plans.push(json!({"stage":"","id":"","count":0}));
            }
            Edit::Remove(i) => {
                self.expanded = None;
                plans.remove(i);
            }
            Edit::Move(i, j) => {
                self.expanded = Some(j);
                plans.swap(i, j);
            }
            Edit::Set(i, key, value) => plans[i][key] = value,
        }
    }

    fn held(&self, plan: &Value) -> Option<i64> {
        self.snapshot
            .as_ref()?
            .data
            .get(plan["id"].as_str()?)
            .copied()
    }

    fn progress(&self, plan: &Value) -> (String, String, Color) {
        let goal = plan["count"].as_i64().unwrap();
        let Some(held) = self.held(plan) else {
            let label = if self.snapshot.is_none() {
                "待识别"
            } else {
                "未识别"
            };
            return (format!("— / {goal}"), label.into(), MUTED);
        };
        let ratio = format!("{held} / {goal}");
        if held < goal {
            (ratio, format!("缺 {}", goal - held), SHORT)
        } else {
            (ratio, "达标".into(), ENOUGH)
        }
    }
}

impl App {
    pub fn reload_inventory(&mut self) {
        let path = data_dir().join("Depot.json");
        if path.exists() {
            match fs::read(path)
                .map_err(anyhow::Error::from)
                .and_then(|data| Ok(serde_json::from_slice(&data)?))
            {
                Ok(snapshot) => self.depot.snapshot = Some(snapshot),
                Err(e) => self.push(Level::Error, format!("读取仓库记录失败 · {e:#}")),
            }
        }
    }

    pub fn item_picker(
        &self,
        key: &Value,
        on_change: impl Fn(String) -> Message + 'static,
    ) -> Ui<'_> {
        let id = key.as_str().unwrap();
        let selected = self.items.get(id).map(|name| Item {
            id: id.into(),
            name: name.clone(),
        });
        combo_box(
            &self.depot.choices,
            "搜索物品名称",
            selected.as_ref(),
            move |item| on_change(item.id),
        )
        .size(14)
        .padding([6, 8])
        .into()
    }

    pub fn depot_view<'a>(&'a self, task: &'a Task) -> Ui<'a> {
        let p = &task.params;
        let plans = p["plans"].as_array().unwrap();
        let depot = &self.depot;
        let met = plans
            .iter()
            .filter(|plan| {
                depot
                    .held(plan)
                    .is_some_and(|n| n >= plan["count"].as_i64().unwrap())
            })
            .count();
        let snapshot = depot.snapshot.as_ref();
        let all = depot.show_all;
        let tab = |name: String, inventory: bool| {
            button(
                text(name)
                    .size(13)
                    .color(if inventory == all { BLUE } else { MUTED }),
            )
            .style(button::text)
            .padding([3, 4])
            .on_press(Message::ShowInventory(inventory))
        };
        let total = snapshot.map_or(0, |s| s.data.len());
        let mut form = column![
            row![
                tab(format!("目标  {met} / {} 达标", plans.len()), false),
                space().width(Fill),
                tab(format!("全部库存 {total}"), true),
            ]
            .align_y(Center),
            rule::horizontal(1),
        ]
        .spacing(3);
        if all {
            let Some(s) = snapshot else {
                return form
                    .push(text("完成仓库识别后在这里查看库存").size(13).color(MUTED))
                    .into();
            };
            form = form.push(
                text(format!("上次识别 · 国服日期 {}", s.day))
                    .size(12)
                    .color(MUTED),
            );
            for (id, held) in &s.data {
                let name = self.items.get(id).map_or("未知物品", String::as_str);
                form = form.push(
                    row![
                        text(name).size(14).width(Fill),
                        text(held).size(14).color(BLUE)
                    ]
                    .padding([2, 5]),
                );
            }
            return form.into();
        }
        form = form.push(
            row![
                text("物品").size(13).color(MUTED).width(Fill),
                text("关卡").size(13).color(MUTED).width(49),
                text("现有 / 目标")
                    .size(13)
                    .color(MUTED)
                    .width(124)
                    .align_x(iced::Right),
                text("状态")
                    .size(13)
                    .color(MUTED)
                    .width(45)
                    .align_x(iced::Right)
            ]
            .padding([2, 4])
            .spacing(4),
        );
        for (i, plan) in plans.iter().enumerate() {
            let open = depot.expanded == Some(i);
            let name = self
                .items
                .get(plan["id"].as_str().unwrap())
                .map_or("选择物品", String::as_str);
            let (ratio, label, tone) = depot.progress(plan);
            let line = row![
                text(name).size(13).width(Fill),
                text(plan["stage"].as_str().unwrap())
                    .size(12)
                    .width(49)
                    .color(MUTED),
                text(ratio)
                    .size(12)
                    .color(tone)
                    .width(124)
                    .align_x(iced::Right),
                text(label)
                    .size(12)
                    .color(tone)
                    .width(45)
                    .align_x(iced::Right)
            ]
            .spacing(4)
            .align_y(Center);
            form = form.push(
                button(line)
                    .padding([2, 4])
                    .width(Fill)
                    .style(button::text)
                    .on_press(Message::ExpandPlan((!open).then_some(i))),
            );
            if !open {
                continue;
            }
            let action = |label: &'static str, change: Option<Edit>| {
                button(text(label).size(13))
                    .padding([3, 6])
                    .style(button::text)
                    .on_press_maybe(change.map(Message::Plan))
            };
            form = form
                .push(self.item_picker(&plan["id"], move |id| {
                    Message::Plan(Edit::Set(i, "id", json!(id)))
                }))
                .push(
                    row![
                        input("关卡", plan["stage"].as_str().unwrap()).on_input(move |s| {
                            Message::Plan(Edit::Set(i, "stage", json!(s.trim())))
                        }),
                        count(&plan["count"], "目标数量", move |n| Message::Plan(
                            Edit::Set(i, "count", json!(n))
                        ))
                    ]
                    .spacing(6),
                )
                .push(row![
                    action("上移", i.checked_sub(1).map(|j| Edit::Move(i, j))),
                    action(
                        "下移",
                        (i + 1 < plans.len()).then_some(Edit::Move(i, i + 1))
                    ),
                    space().width(Fill),
                    action("删除", Some(Edit::Remove(i))),
                ])
                .push(rule::horizontal(1));
        }
        form.push(
            button(text("＋ 添加计划").size(13))
                .style(button::subtle)
                .on_press(Message::Plan(Edit::Add)),
        )
        .push(rule::horizontal(1))
        .push(
            checkbox(p["auto_series"] == true)
                .size(15)
                .text_size(13)
                .label("自动调整代理倍率")
                .on_toggle(|on| Message::Param("auto_series", json!(on))),
        )
        .push(
            checkbox(p["only_first"] == true)
                .size(15)
                .text_size(13)
                .label("只刷第一项不足的物品")
                .on_toggle(|on| Message::Param("only_first", json!(on))),
        )
        .push(input("任务名称", &task.name).on_input(Message::Rename))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_use_only_identified_stock() {
        let mut depot = Panel::default();
        let plan = json!({"id":"3303","count":100});
        assert_eq!(depot.progress(&plan).1, "待识别");
        let mut data = BTreeMap::new();
        for (held, label) in [
            (None, "未识别"),
            (Some(0), "缺 100"),
            (Some(99), "缺 1"),
            (Some(112), "达标"),
        ] {
            if let Some(n) = held {
                data.insert("3303".to_owned(), n);
            }
            depot.snapshot = Some(Snapshot {
                day: "2026-12-30".into(),
                data: data.clone(),
            });
            assert_eq!(depot.progress(&plan).1, label);
        }
        assert_eq!(depot.progress(&plan).0, "112 / 100");
    }
}
