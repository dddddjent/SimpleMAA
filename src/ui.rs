use crate::{
    App, Level, Message, Page, Scope,
    config::{Kind, Method, Status, game_day, is_open},
    options,
    runner::Operation,
    special::Tool,
};
use Message::*;
use iced::{
    Border, Center, Color, Element, Fill, FillPortion, Font, Theme, color, font,
    widget::{
        Column, button, checkbox, column, container, image, pick_list, row, rule, scrollable,
        space, text, text_input,
    },
};

pub const BLUE: Color = color!(0x82bbff);
pub const INK: Color = color!(0xe7edf7);
pub const MUTED: Color = color!(0xa3b2c7);
pub const BASE: Color = color!(0x10151d);
const PANEL: Color = color!(0x19212c);
pub(crate) const HIGHLIGHT: Color = color!(0x223f61);
pub(crate) const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..Font::with_name("Noto Sans CJK SC")
};
type Ui<'a> = Element<'a, Message>;

pub(crate) fn surface(_: &Theme) -> container::Style {
    container::Style::default()
        .background(PANEL)
        .border(Border {
            color: color!(0x2c3848),
            radius: 10.into(),
            width: 1.,
        })
}
fn flat(label: &str, message: Option<Message>) -> Ui<'_> {
    button(text(label).size(13))
        .style(button::text)
        .padding([4, 6])
        .on_press_maybe(message)
        .into()
}
pub(crate) fn title(label: &str) -> Ui<'_> {
    text(label).size(17).font(BOLD).into()
}
fn badge<'a>(s: impl Into<String>) -> Ui<'a> {
    container(text(s.into()).size(12).color(BLUE))
        .padding([3, 8])
        .style(|_| {
            container::Style::default()
                .background(HIGHLIGHT)
                .border(iced::border::rounded(6))
        })
        .into()
}

impl App {
    pub fn view(&self) -> Ui<'_> {
        let header = container(self.header())
            .padding([14, 22])
            .style(|_| container::background(PANEL));
        let panels = match self.page {
            Page::Queue => row![self.queue(), self.editor(), self.log_view()],
            Page::Special => row![self.special.sidebar(), self.special_view()],
            Page::Settings => row![self.settings_view(), self.log_view()],
        };
        let body = panels.spacing(12).height(Fill).padding(14);
        let page = container(column![header, body]).style(|_| container::background(BASE));
        if let Some(dialog) = &self.queue_dialog {
            iced::widget::stack![page, dialog.view(&self.config)].into()
        } else {
            page.into()
        }
    }

    fn header(&self) -> Ui<'_> {
        let mark = iced::widget::image(self.logo.clone()).width(42).height(42);
        let tab = |page: Page| {
            let active = self.page == page;
            button(
                text(page.name())
                    .font(BOLD)
                    .size(16)
                    .color(if active { BLUE } else { MUTED }),
            )
            .padding([7, 12])
            .style(move |t, status| {
                let mut style = button::text(t, status);
                if active {
                    style.background = Some(HIGHLIGHT.into());
                }
                style.border = iced::border::rounded(7);
                style
            })
            .on_press(Navigate(page))
        };
        let (status, action) = match &self.run {
            None if self.page == Page::Special && self.special.tool == Tool::Recruit => (
                if self.settings.installed.is_some() {
                    "不刷新标签，需手动确认招募".into()
                } else {
                    "请先在设置中安装 MaaCore".into()
                },
                button(
                    text(if self.special.result.is_some() {
                        "识别下一组"
                    } else {
                        "开始识别"
                    })
                    .font(BOLD)
                    .size(15)
                    .center()
                    .width(Fill),
                )
                .on_press_maybe(self.settings.installed.is_some().then_some(Recognize)),
            ),
            None if self.page != Page::Queue => (
                if self.page == Page::Settings {
                    "设置自动保存".into()
                } else {
                    String::new()
                },
                button(text("返回队列").font(BOLD).size(15).center().width(Fill))
                    .style(button::secondary)
                    .on_press(Navigate(Page::Queue)),
            ),
            None => (
                format!(
                    "国服官服   ·   {}   ·   WebGPU {}",
                    Method(&self.config.settings.profile),
                    self.config.gpu
                ),
                button(text("开始任务").font(BOLD).size(15).center().width(Fill)).on_press_maybe(
                    (self.count() > 0 && self.settings.installed.is_some())
                        .then_some(Start(Scope::Queue)),
                ),
            ),
            Some(r) => {
                let elapsed = self.started.elapsed().as_secs();
                let now = self
                    .config
                    .queue()
                    .tasks
                    .iter()
                    .find(|task| task.status == Status::Running)
                    .map(|task| task.title())
                    .unwrap_or_else(|| {
                        match r.operation {
                            Operation::Screenshot => "测试连接",
                            Operation::Recognize => "公招识别",
                            Operation::Queue => "正在连接",
                        }
                        .to_owned()
                    });
                (
                    format!("{now}   ·   {:02}:{:02}", elapsed / 60, elapsed % 60),
                    button(
                        text(if r.waiting_for_combat() {
                            "立即停止"
                        } else if r.stopping() {
                            "正在停止…"
                        } else if r.operation == Operation::Recognize {
                            "停止识别"
                        } else if r.operation == Operation::Screenshot {
                            "停止测试"
                        } else {
                            "停止任务"
                        })
                        .font(BOLD)
                        .size(15)
                        .center()
                        .width(Fill),
                    )
                    .style(button::danger)
                    .on_press_maybe((!r.stopping() || r.waiting_for_combat()).then_some(Stop)),
                )
            }
        };
        row![
            mark,
            text("SimpleMAA").font(BOLD).size(21),
            space().width(6),
            rule::vertical(1),
            space().width(6),
            tab(Page::Queue),
            tab(Page::Special),
            tab(Page::Settings),
            space().width(Fill),
            text(status).color(MUTED).size(14),
            space().width(4),
            action.width(130).padding([10, 12])
        ]
        .height(42)
        .align_y(Center)
        .spacing(10)
        .into()
    }

    fn queue(&self) -> Ui<'_> {
        let tasks = &self.config.queue().tasks;
        let idle = self.run.is_none();
        let n = tasks.len();
        let i = self.config.queue().selected;
        let total = self.config.task_count();
        let all = self.count() == total;
        let head = row![
            text("任务").size(14).color(MUTED),
            badge(format!("{} / {total}", self.count())),
            space().width(Fill),
            flat(
                if all { "全不选" } else { "全选" },
                (idle && total > 0).then_some(All(!all))
            ),
            flat("反选", (idle && total > 0).then_some(Invert))
        ]
        .spacing(4)
        .align_y(Center);
        let today = game_day();
        let mut list = Column::new().spacing(2).padding([0, 8]);
        for (index, task) in tasks.iter().enumerate() {
            let selected = index == i;
            if task.kind == Kind::Spacer {
                list = list.push(
                    container(rule::horizontal(1))
                        .padding([8, 10])
                        .width(Fill)
                        .style(move |_| {
                            container::background(if selected { HIGHLIGHT } else { PANEL })
                        }),
                );
                continue;
            }
            let stage = task.params["stage"].as_str().unwrap_or_default();
            let summary = if task.kind == Kind::Reclamation {
                crate::reclamation::summary(&task.params)
            } else if task.kind == Kind::Roguelike {
                crate::rogue::summary(&task.params)
            } else if task.kind == Kind::Mechanist {
                crate::mechanist::summary(&task.params)
            } else if task.kind != Kind::Fight {
                ""
            } else if !is_open(stage, today) {
                "未开放"
            } else if stage.is_empty() && task.params["custom_stage"] == true {
                "待填写"
            } else if stage.is_empty() {
                "当前"
            } else if stage.ends_with("Annihilation") {
                if stage == "Annihilation" {
                    "当期"
                } else {
                    "指定剿灭"
                }
            } else if task.name.is_empty() {
                ""
            } else {
                stage
            };
            let (tag, tone, bg) = match task.status {
                Status::Idle => (summary, MUTED, if selected { HIGHLIGHT } else { PANEL }),
                Status::Running => ("执行中", BLUE, color!(0x20395d)),
                Status::Completed => ("已完成", color!(0x8be9ae), color!(0x1d3b35)),
                Status::Review => ("待确认", color!(0xffc477), color!(0x403426)),
                Status::Failed => ("失败", color!(0xff9399), color!(0x472932)),
                Status::Skipped => ("已跳过", MUTED, color!(0x262e38)),
                Status::Stopped => ("已停止", color!(0xffc477), color!(0x403426)),
            };
            let label_color = match task.status {
                Status::Idle if selected => BLUE,
                Status::Idle if task.enabled => INK,
                _ => tone,
            };
            let label = text(task.title()).width(Fill).size(14).color(label_color);
            let select = container(
                row![label, text(tag).size(12).color(tone)]
                    .align_y(Center)
                    .spacing(4),
            )
            .width(Fill)
            .padding([5, 3]);
            let line = row![
                checkbox(task.enabled)
                    .size(16)
                    .on_toggle_maybe(idle.then_some(move |v| Toggle(index, v))),
                select
            ]
            .spacing(7)
            .align_y(Center);
            list = list.push(container(line).padding([0, 8]).width(Fill).style(move |_| {
                container::Style::default().background(bg).border(Border {
                    radius: 6.into(),
                    width: if selected { 1.0 } else { 0.0 },
                    color: BLUE,
                })
            }));
        }
        let can_edit = idle && n > 0;
        let mut tools = row![
            flat("上移", (can_edit && i > 0).then_some(Shift(-1))),
            flat("下移", (can_edit && i + 1 < n).then_some(Shift(1))),
            flat(
                "复制",
                (can_edit && tasks[i].kind != Kind::StartUp).then_some(Duplicate)
            ),
            flat("删除", can_edit.then_some(Delete))
        ]
        .align_y(Center);
        if self.config.queue().deleted.is_some() {
            tools = tools.push(flat("撤销", idle.then_some(Undo)));
        }
        let kinds: Vec<_> = Kind::ALL
            .into_iter()
            .filter(|k| *k != Kind::StartUp || !tasks.iter().any(|t| t.kind == Kind::StartUp))
            .collect();
        let mut bottom = column![tools].spacing(6);
        if idle {
            bottom = bottom.push(
                pick_list(kinds, None::<Kind>, Add)
                    .text_size(14)
                    .width(Fill)
                    .padding([7, 10])
                    .placeholder("＋  添加任务"),
            );
        }
        container(column![
            container(column![self.queue_picker(), head].spacing(4)).padding([10, 12]),
            scrollable(crate::drag::sortable(list, idle))
                .id("queue")
                .height(Fill)
                .width(Fill),
            container(bottom).padding([11, 12])
        ])
        .height(Fill)
        .width(268)
        .style(surface)
        .into()
    }

    fn editor(&self) -> Ui<'_> {
        let body: Ui = if let Some(task) =
            self.config.queue().tasks.get(self.config.queue().selected)
        {
            let head = row![
                title(task.kind.label()),
                space().width(Fill),
                text(format!("第 {:02} 行", self.config.queue().selected + 1))
                    .size(13)
                    .color(MUTED)
            ]
            .align_y(Center);
            let panel = container(options::view(task, self)).padding([2, 14]);
            let mut content = column![container(head).padding([16, 18])];
            if self.run.is_some() {
                content = content.push(container(badge("执行中，任务选项已锁定")).padding([6, 18]));
            }
            content = content.push(scrollable(panel).height(Fill).width(Fill).id("options"));
            if self.run.is_none() && task.kind != Kind::Spacer && self.settings.installed.is_some()
            {
                let actions = row![
                    flat("仅运行此项", Some(Start(Scope::Once))),
                    space().width(Fill),
                    flat("从此处运行已勾选项", Some(Start(Scope::FromHere)))
                ];
                content = content.push(container(actions).padding([12, 14]));
            }
            content.push(space().height(4)).into()
        } else {
            container(text("请从左侧添加任务").color(MUTED))
                .center(Fill)
                .into()
        };
        container(body)
            .style(surface)
            .width(FillPortion(10))
            .height(Fill)
            .into()
    }

    fn settings_view(&self) -> Ui<'_> {
        let cfg = &self.config.settings;
        let panel = &self.settings;
        let idle = self.run.is_none();
        let ready = panel.installed.is_some();
        let testing = self
            .run
            .as_ref()
            .is_some_and(|r| r.operation == Operation::Screenshot);
        fn field<'a>(label: &'static str, widget: Ui<'a>) -> iced::widget::Row<'a, Message> {
            row![text(label).size(14).width(70).color(MUTED), widget]
                .spacing(6)
                .align_y(Center)
        }
        let controls: Ui = if idle {
            column![
                field(
                    "连接方式",
                    pick_list(
                        panel.profiles.iter().map(|v| Method(v)).collect::<Vec<_>>(),
                        Some(Method(&cfg.profile)),
                        |v| Profile(v.0.to_owned())
                    )
                    .width(Fill)
                    .text_size(14)
                    .padding(8)
                    .into()
                ),
                field(
                    "连接地址",
                    text_input("IP:端口 或设备序列号", &self.config.address)
                        .on_input(Address)
                        .size(14)
                        .padding(8)
                        .into()
                ),
                field(
                    "ADB 路径",
                    text_input("/usr/bin/adb", &self.config.adb)
                        .on_input(AdbPath)
                        .size(14)
                        .padding(8)
                        .into()
                ),
                field(
                    "触控方式",
                    pick_list(
                        ["adb", "minitouch", "maatouch", "MaaFwAdb"].map(Method),
                        Some(Method(&cfg.touch)),
                        |s| Touch(s.0.to_owned())
                    )
                    .width(Fill)
                    .text_size(14)
                    .padding(8)
                    .into()
                ),
                checkbox(cfg.adb_lite)
                    .label("使用 ADB Lite")
                    .size(16)
                    .text_size(14)
                    .on_toggle(AdbLite),
                text(if cfg.adb_lite {
                    "ADB Lite 不支持原图直传。"
                } else {
                    "核心自动测速，选择最快的截图方式。"
                })
                .size(12)
                .color(MUTED),
            ]
            .spacing(12)
            .into()
        } else {
            column![
                field(
                    "连接方式",
                    text(Method(&cfg.profile).to_string()).size(14).into()
                ),
                field("连接地址", text(&self.config.address).size(14).into()),
                field("ADB 路径", text(&self.config.adb).size(14).into()),
                field(
                    "触控方式",
                    text(Method(&cfg.touch).to_string()).size(14).into()
                ),
                badge("操作结束后可修改连接"),
            ]
            .spacing(14)
            .into()
        };
        let shot: Ui = match &panel.preview {
            Some(handle) => image(handle.clone()).width(Fill).height(Fill).into(),
            None => text(if testing {
                "正在获取画面…"
            } else {
                "截图预览"
            })
            .color(MUTED)
            .size(14)
            .into(),
        };
        let preview = column![
            container(shot)
                .center_x(Fill)
                .center_y(179)
                .style(|_| container::Style::default()
                    .background(BASE)
                    .border(iced::border::rounded(6))),
            button(
                text(if panel.preview.is_some() {
                    "重新截图"
                } else {
                    "测试连接并截图"
                })
                .size(14)
                .center()
                .width(Fill)
            )
            .on_press_maybe((idle && ready).then_some(TestConnection))
            .width(Fill)
            .padding(8)
        ]
        .spacing(10)
        .width(FillPortion(10));
        let connection = column![
            row![
                title("连接"),
                space().width(Fill),
                badge(format!("WebGPU {}", self.config.gpu))
            ]
            .align_y(Center),
            row![container(controls).width(FillPortion(11)), preview].spacing(20)
        ]
        .spacing(18);
        let version = panel
            .installed
            .as_ref()
            .map_or_else(|| "未安装".into(), |i| format!("v{}", i.version));
        let update = column![
            row![
                title("MaaCore 更新"),
                badge(version),
                space().width(Fill),
                text("GitHub  ·  稳定版").size(13).color(MUTED)
            ]
            .spacing(10)
            .align_y(Center),
            checkbox(cfg.auto_update)
                .label("启动时自动检查并下载更新")
                .size(16)
                .text_size(14)
                .on_toggle(AutoUpdate),
            text("更新包含核心和资源，下载后重启 SimpleMAA 生效。")
                .size(13)
                .color(MUTED),
            row![
                button(
                    text(if ready {
                        "检查并更新"
                    } else {
                        "下载并安装"
                    })
                    .size(14)
                )
                .padding([8, 16])
                .style(button::secondary)
                .on_press_maybe((panel.job.is_none() && !panel.pending).then_some(CheckUpdate)),
                text(&panel.progress).color(MUTED).size(13).width(Fill)
            ]
            .spacing(16)
            .align_y(Center)
        ]
        .spacing(14);
        let body = column![connection, rule::horizontal(1), update]
            .spacing(24)
            .padding(22);
        container(scrollable(body).width(Fill).height(Fill))
            .style(surface)
            .width(FillPortion(18))
            .height(Fill)
            .into()
    }

    fn log_view(&self) -> Ui<'_> {
        let head = row![
            title("运行日志"),
            space().width(Fill),
            flat("复制", Some(Copy)),
            flat("清空", Some(Clear))
        ]
        .align_y(Center);
        let mut entries = Column::new().spacing(10).width(Fill).padding([5, 16]);
        for l in &self.logs {
            let tone = match l.level {
                Level::Info => INK,
                Level::Detail => MUTED,
                Level::Good => color!(0x60dfb4),
                Level::Warn => color!(0xffc477),
                Level::Error => color!(0xff8b92),
            };
            entries = entries.push(
                row![
                    text(&l.stamp)
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(color!(0x8d9fb8))
                        .width(64),
                    text(&l.body)
                        .size(14)
                        .color(tone)
                        .width(Fill)
                        .wrapping(text::Wrapping::WordOrGlyph)
                ]
                .spacing(6),
            );
        }
        let footer = row![
            checkbox(self.follow)
                .size(16)
                .text_size(13)
                .label("自动跟随")
                .on_toggle(Follow),
            space().width(Fill),
            text(format!("{} 条", self.logs.len()))
                .size(12)
                .color(MUTED)
        ]
        .align_y(Center);
        container(column![
            container(head).padding([13, 16]),
            scrollable(entries).width(Fill).height(Fill).id("log"),
            container(footer).padding([14, 16])
        ])
        .height(Fill)
        .width(FillPortion(11))
        .style(surface)
        .into()
    }
}
