use crate::{Message, options::Ui, ui::MUTED};
use anyhow::{Context, Result, ensure};
use iced::{
    Center, Fill,
    widget::{button, checkbox, column, combo_box, row, text},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const START: &str = "core_char_list";
const PREPARE: &str = "collectible_mode_core_char_list";

#[derive(Default)]
pub struct Roster {
    professions: BTreeMap<String, BTreeSet<String>>,
    choices: [[combo_box::State<String>; 3]; 2],
}

impl Roster {
    pub fn load(chars: &Value) -> Result<Self> {
        let mut roster = Self::default();
        for (id, info) in chars.as_object().context("缺少干员列表")? {
            if id.starts_with("char_") {
                let name = info["name"].as_str().context("缺少干员名称")?;
                let job = info["profession"].as_str().context("缺少干员职业")?;
                roster
                    .professions
                    .entry(name.into())
                    .or_default()
                    .insert(job.into());
            }
        }
        let names: Vec<_> = roster.professions.keys().cloned().collect();
        for state in roster.choices.iter_mut().flatten() {
            *state = combo_box::State::new(names.clone());
        }
        Ok(roster)
    }

    // iced 0.14 的内置匹配器只保留 ASCII 字母和数字，中文需按原名筛选。
    pub fn search(&mut self, key: &str, index: usize, query: String) {
        let term = query.trim().to_ascii_lowercase();
        let names = self
            .professions
            .keys()
            .filter(|name| name.to_ascii_lowercase().contains(&term))
            .cloned()
            .collect();
        self.choices[usize::from(key == PREPARE)][index] =
            combo_box::State::with_selection(names, Some(&query));
    }

    pub fn validate(&self, native: &Value) -> Result<()> {
        for (key, label) in [(START, "开局"), (PREPARE, "准备局")] {
            let Some(value) = native.get(key) else {
                continue;
            };
            let list = value.as_array().context("开局干员配置应为数组")?;
            ensure!(list.len() <= 3, "{label}最多指定三名干员");
            let mut names = Vec::new();
            let mut jobs = Vec::new();
            for op in list {
                let name = op["name"].as_str().context("缺少开局干员名称")?;
                ensure!(!names.contains(&name), "{label}重复选择了{name}");
                names.push(name);
                jobs.push(
                    self.professions
                        .get(name)
                        .with_context(|| format!("{label}干员「{name}」不在当前资源中"))?,
                );
            }
            ensure!(
                distinct_jobs(&jobs, &mut Vec::new()),
                "{label}干员职业重复，请调整 {}",
                names.join("、")
            );
        }
        Ok(())
    }

    pub fn view<'a>(&'a self, p: &Value, key: &'static str) -> Ui<'a> {
        let list = p[key].as_array().unwrap();
        let choices = &self.choices[usize::from(key == PREPARE)];
        let mut form = column![].spacing(6);
        // 直接在下一空位搜索添加，不向核心传入占位干员。
        for (i, state) in choices.iter().enumerate().take(list.len() + 1) {
            let op = list.get(i);
            let selected = op.map(|v| v["name"].as_str().unwrap().to_owned());
            let entries = list.clone();
            let picker = combo_box(
                state,
                if i == 0 {
                    "自动 · 搜索干员"
                } else {
                    "搜索并添加干员"
                },
                selected.as_ref(),
                move |name| Message::Param(key, select(entries.clone(), i, name)),
            )
            .on_open(Message::RosterSearch(key, i, String::new()))
            .on_close(Message::RosterSearch(key, i, String::new()))
            .on_input(move |query| Message::RosterSearch(key, i, query))
            .width(Fill)
            .menu_height(210)
            .size(14)
            .padding([6, 8]);
            let mut line = row![text((i + 1).to_string()).size(13).color(MUTED), picker]
                .align_y(Center)
                .spacing(7);
            if let Some(op) = op {
                let entries = list.clone();
                let support = checkbox(op["use_support"] == true)
                    .label("助战")
                    .size(16)
                    .spacing(4)
                    .text_size(13)
                    .on_toggle(move |on| {
                        let mut next = entries.clone();
                        next[i]["use_support"] = Value::Bool(on);
                        Message::Param(key, Value::Array(next))
                    });
                let mut next = list.clone();
                next.remove(i);
                let remove = button(text(if next.is_empty() { "自动" } else { "移除" }).size(13))
                    .padding([4, 2])
                    .style(button::text)
                    .on_press(Message::Param(key, Value::Array(next)));
                line = line.push(support).push(remove);
            }
            form = form.push(line);
        }
        if list.len() > 1 {
            form = form.push(
                button(text("全部改为自动").size(13))
                    .style(button::text)
                    .padding([3, 2])
                    .on_press(Message::Param(key, json!([]))),
            );
        }
        form.into()
    }
}

fn select(mut list: Vec<Value>, index: usize, name: String) -> Value {
    if let Some(other) = list.iter().position(|op| op["name"] == name) {
        if index < list.len() {
            list.swap(index, other);
        }
    } else {
        let op = json!({"name":name, "use_support":false});
        if index == list.len() {
            list.push(op);
        } else {
            list[index] = op;
        }
    }
    Value::Array(list)
}

// 阿米娅可有多个职业。只要这至多三名干员存在一种互不重复的分配即可。
fn distinct_jobs<'a>(jobs: &[&'a BTreeSet<String>], used: &mut Vec<&'a str>) -> bool {
    let Some((&first, rest)) = jobs.split_first() else {
        return true;
    };
    first.iter().any(|job| {
        if used.contains(&job.as_str()) {
            return false;
        }
        used.push(job);
        let ok = distinct_jobs(rest, used);
        used.pop();
        ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_multiclass() {
        let mut roster = Roster::load(&json!({
            "char_1":{"name":"阿米娅","profession":"CASTER"},
            "char_2":{"name":"阿米娅","profession":"WARRIOR"},
            "char_3":{"name":"煌","profession":"WARRIOR"},
            "char_4":{"name":"锏","profession":"WARRIOR"},
            "token_1":{"name":"召唤物"}
        }))
        .unwrap();
        roster.search(START, 0, "米娅".into());
        assert_eq!(roster.choices[0][0].options(), &["阿米娅".to_string()]);
        assert_eq!(roster.choices[1][0].options().len(), 3);
        assert!(
            roster
                .validate(&json!({"core_char_list":[{"name":"煌"},{"name":"阿米娅"}]}))
                .is_ok()
        );
        assert!(
            roster
                .validate(&json!({"core_char_list":[{"name":"阿米娅"},{"name":"阿米娅"}]}))
                .is_err()
        );
        assert!(
            roster
                .validate(&json!({"collectible_mode_core_char_list":[{"name":"煌"},{"name":"锏"}]}))
                .is_err()
        );
    }

    #[test]
    fn support_follows_operator() {
        let a = json!({"name":"维什戴尔","use_support":true});
        let b = json!({"name":"芬","use_support":false});
        let updated = select(vec![a.clone(), b.clone()], 1, "维什戴尔".into());
        assert_eq!(updated, json!([b, a]));
    }
}
