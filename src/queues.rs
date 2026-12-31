use crate::{App, Config, Level, Message, config::Queue, options, ui};
use iced::{
    Center, Color, Element, Fill, Task,
    widget::{button, column, container, opaque, operation, pick_list, row, space, text},
};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    New,
    Rename,
    Duplicate,
    Delete,
}

impl fmt::Display for Edit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::New => "新建队列",
            Self::Rename => "重命名",
            Self::Duplicate => "复制队列",
            Self::Delete => "删除队列",
        })
    }
}

#[derive(Debug, Clone)]
pub enum Action {
    Switch(usize),
    Open(Edit),
    Input(String),
    Confirm,
    Cancel,
}

pub struct Dialog {
    edit: Edit,
    name: String,
}

impl Dialog {
    fn new(edit: Edit, cfg: &Config) -> Self {
        let current = &cfg.queue().name;
        let name = match edit {
            Edit::New => String::new(),
            Edit::Duplicate => {
                let base = format!("{current} 副本");
                let mut name = base.clone();
                let mut number = 2;
                while cfg.queues.iter().any(|q| q.name == name) {
                    name = format!("{base} {number}");
                    number += 1;
                }
                name
            }
            _ => current.clone(),
        };
        Self { edit, name }
    }

    fn error(&self, cfg: &Config) -> Option<&'static str> {
        let name = self.name.trim();
        if self.edit == Edit::Delete {
            return (cfg.queues.len() == 1).then_some("至少保留一个队列");
        }
        if name.is_empty() {
            return Some("请输入队列名称");
        }
        cfg.queues
            .iter()
            .enumerate()
            .any(|(i, q)| q.name == name && !(self.edit == Edit::Rename && i == cfg.active))
            .then_some("已有同名队列")
    }

    fn apply(&self, cfg: &mut Config) {
        let name = self.name.trim();
        match self.edit {
            Edit::New | Edit::Duplicate => {
                let queue = if self.edit == Edit::New {
                    Queue::new(name, Vec::new())
                } else {
                    cfg.queue().duplicate(name)
                };
                cfg.queues.push(queue);
                cfg.active = cfg.queues.len() - 1;
            }
            Edit::Rename => cfg.queue_mut().name = name.into(),
            Edit::Delete => {
                cfg.queues.remove(cfg.active);
                cfg.active = cfg.active.min(cfg.queues.len() - 1);
            }
        }
    }

    pub fn view(&self, cfg: &Config) -> Element<'_, Message> {
        let error = self.error(cfg);
        let confirm = error.is_none().then_some(Message::Queue(Action::Confirm));
        let delete = self.edit == Edit::Delete;
        let mut body = column![text(self.edit.to_string()).size(19)].spacing(14);
        if delete {
            body = body.push(
                text(format!(
                    "确定删除「{}」及其中的 {} 项任务？此操作无法撤销。",
                    cfg.queue().name,
                    cfg.task_count()
                ))
                .size(15),
            );
        } else {
            body = body.push(
                options::input("队列名称", &self.name)
                    .id("queue-name")
                    .on_input(|s| Message::Queue(Action::Input(s)))
                    .on_submit_maybe(confirm.clone()),
            );
        }
        if let Some(reason) = error {
            body = body.push(text(reason).size(13).color(ui::MUTED));
        }
        let buttons = row![
            space().width(Fill),
            button("取消")
                .style(button::secondary)
                .on_press(Message::Queue(Action::Cancel)),
            button(if delete { "确认删除" } else { "确定" })
                .style(if delete {
                    button::danger
                } else {
                    button::primary
                })
                .on_press_maybe(confirm)
        ]
        .spacing(10);
        let card = container(body.push(buttons))
            .width(360)
            .padding(22)
            .style(ui::surface);
        opaque(
            container(card)
                .center(Fill)
                .style(|_| container::background(Color::BLACK.scale_alpha(0.55))),
        )
    }
}

impl App {
    pub fn queue_picker(&self) -> Element<'_, Message> {
        let cfg = &self.config;
        let name = cfg.queue().name.as_str();
        if self.run.is_some() {
            return row![
                text(name).size(16).width(Fill),
                text("执行中").size(13).color(ui::BLUE)
            ]
            .align_y(Center)
            .height(34)
            .into();
        }
        let names = cfg
            .queues
            .iter()
            .map(|q| q.name.as_str())
            .collect::<Vec<_>>();
        let mut edits = vec![Edit::New, Edit::Rename, Edit::Duplicate];
        if cfg.queues.len() > 1 {
            edits.push(Edit::Delete);
        }
        row![
            pick_list(names, Some(name), move |name| {
                let index = cfg.queues.iter().position(|q| q.name == name).unwrap();
                Message::Queue(Action::Switch(index))
            })
            .text_size(15)
            .width(Fill)
            .padding([7, 9]),
            pick_list(edits, None::<Edit>, |edit| Message::Queue(Action::Open(
                edit
            )))
            .placeholder("管理队列")
            .style(|theme, status| pick_list::Style {
                placeholder_color: ui::INK,
                ..pick_list::default(theme, status)
            })
            .text_size(14)
            .width(88)
            .padding([7, 7])
        ]
        .spacing(8)
        .align_y(Center)
        .into()
    }

    pub fn manage_queue(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Open(edit) => {
                self.queue_dialog = Some(Dialog::new(edit, &self.config));
                if edit == Edit::Delete {
                    return Task::none();
                }
                return operation::focus("queue-name").chain(operation::select_all("queue-name"));
            }
            Action::Input(s) => {
                self.queue_dialog.as_mut().unwrap().name = s;
                return Task::none();
            }
            Action::Cancel => {
                self.queue_dialog = None;
                return Task::none();
            }
            Action::Switch(index) => {
                if index == self.config.active {
                    return Task::none();
                }
                self.config.active = index;
            }
            Action::Confirm => {
                let dialog = self.queue_dialog.as_ref().unwrap();
                if dialog.error(&self.config).is_some() {
                    return Task::none();
                }
                dialog.apply(&mut self.config);
                self.queue_dialog = None;
            }
        }
        self.depot.expanded = None;
        self.depot.show_all = false;
        self.save_config();
        self.push(
            Level::Info,
            format!(
                "当前队列「{}」 · 已勾选 {} 项",
                self.config.queue().name,
                self.count()
            ),
        );
        Task::batch([
            operation::snap_to("queue", operation::RelativeOffset::START),
            operation::snap_to("options", operation::RelativeOffset::START),
            if self.follow {
                operation::snap_to_end("log")
            } else {
                Task::none()
            },
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Scope, Status, runner::Items};
    use serde_json::json;

    #[test]
    fn presets_execute_only_the_active_queue() {
        let mut app = App::with_config(Config::default(), Items::new());
        assert_eq!(app.count(), 12);
        for (index, kind, params) in [
            (1, Kind::Roguelike, crate::rogue::params()),
            (
                2,
                Kind::Reclamation,
                json!({"theme":"RelaunchAnchor","mode":16}),
            ),
            (
                3,
                Kind::Mechanist,
                crate::mechanist::native_params(&crate::mechanist::params()),
            ),
        ] {
            app.config.active = index;
            let _ = app.view();
            for scope in [Scope::Queue, Scope::Once, Scope::FromHere] {
                let run = app.run_config(scope);
                let mut tasks = run.enabled_tasks();
                let (i, task) = tasks.next().unwrap();
                assert_eq!((i, task.kind), (0, kind));
                assert_eq!(task.native_params(), params);
                assert!(tasks.next().is_none());
            }
        }
    }

    #[test]
    fn copying_and_switching_keep_edits_and_undo_independent() -> anyhow::Result<()> {
        let mut app = App::with_config(Config::default(), Items::new());
        app.config.queue_mut().tasks[7].status = Status::Completed;
        app.edit(Message::Delete);
        let copy = Dialog::new(Edit::Duplicate, &app.config);
        copy.apply(&mut app.config);
        let copy_index = app.config.active;
        assert_eq!(app.config.queue().name, "日常 副本");
        assert_eq!(app.config.queue().selected, 9);
        assert!(app.config.queue().deleted.is_none());
        assert_eq!(app.config.queue().tasks[7].status, Status::Idle);
        assert_eq!(app.config.queue().tasks.len(), 16);
        assert_ne!(Dialog::new(Edit::Duplicate, &app.config).name, copy.name);
        app.config.queue_mut().tasks[7].params["plans"][0]["count"] = json!(999);
        app.edit(Message::Toggle(1, false));
        app.edit(Message::Reorder { from: 2, to: 5 });
        app.config.active = 0;
        app.edit(Message::Undo);
        assert_eq!(app.config.queue().tasks.len(), 17);
        assert_eq!(app.config.queue().tasks[7].status, Status::Completed);
        assert_eq!(app.config.queue().tasks[7].params["plans"][0]["count"], 100);
        assert!(app.config.queue().tasks[1].enabled);
        assert_eq!(app.config.queue().tasks[2].kind, Kind::Spacer);
        app.config.active = copy_index;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        crate::config::save(&path, &app.config)?;
        let cfg = Config::load(&path)?;
        assert_eq!(cfg.active, copy_index);
        assert_eq!(cfg.queue().selected, 5);
        assert_eq!(cfg.queue().tasks[5].kind, Kind::Spacer);
        assert_eq!(cfg.queue().tasks[7].params["plans"][0]["count"], 999);
        assert!(!cfg.queue().tasks[1].enabled);
        Ok(())
    }

    #[test]
    fn names_empty_queues_and_last_queue() {
        let mut app = App::with_config(Config::default(), Items::new());
        let mut new = Dialog::new(Edit::New, &app.config);
        for invalid in ["   ", " 肉鸽 "] {
            new.name = invalid.into();
            assert!(new.error(&app.config).is_some());
        }
        new.name = "  自定义  ".into();
        new.apply(&mut app.config);
        assert_eq!(app.config.queue().name, "自定义");
        assert!(app.config.queue().tasks.is_empty());
        let _ = app.view();
        app.edit(Message::Add(Kind::Fight));
        let mut rename = Dialog::new(Edit::Rename, &app.config);
        rename.name = "活动".into();
        rename.apply(&mut app.config);
        assert_eq!(app.config.queue().name, "活动");
        assert_eq!(app.count(), 1);
        while app.config.queues.len() > 1 {
            Dialog::new(Edit::Delete, &app.config).apply(&mut app.config);
        }
        assert_eq!(app.config.queue().name, "日常");
        assert!(
            Dialog::new(Edit::Delete, &app.config)
                .error(&app.config)
                .is_some()
        );
    }
}
