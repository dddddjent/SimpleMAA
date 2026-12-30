use super::{Combination, Options, Panel, Potentials, Recognition, Tool};
use crate::{
    App,
    Message::*,
    options::Ui,
    runner::Operation,
    ui::{BASE, BLUE, BOLD, HIGHLIGHT, INK, MUTED, surface, title},
};
use iced::{
    Center, Color, Fill, color,
    widget::{
        Column, Row, button, checkbox, column, container, pick_list, row, rule, scrollable, space,
        text,
    },
};
use std::fmt;

const GREEN: Color = color!(0x80e6b4);

fn rarity(level: u8) -> Color {
    match level {
        6 => color!(0xff975f),
        5 => color!(0xffd57f),
        4 => color!(0xd0bfff),
        3 => BLUE,
        1 => GREEN,
        _ => MUTED,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Minutes(u16);
impl fmt::Display for Minutes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl Panel {
    pub fn sidebar(&self) -> Ui<'_> {
        let item = |tool, name: &'static str, note: &'static str| {
            let selected = self.tool == tool;
            button(
                row![
                    text(name)
                        .size(15)
                        .width(Fill)
                        .color(if selected { BLUE } else { INK }),
                    text(note).size(12).color(MUTED)
                ]
                .align_y(Center),
            )
            .style(move |theme, state| {
                let mut style = button::text(theme, state);
                if selected {
                    style.background = Some(HIGHLIGHT.into());
                    style.border = iced::border::rounded(6).color(BLUE).width(1);
                }
                style
            })
            .padding([10, 12])
            .on_press(SelectTool(tool))
        };
        container(
            column![
                container(title("特殊任务")).padding([6, 10]),
                item(Tool::Recruit, "公招识别", ""),
                item(Tool::MiniGame, "小游戏", "暂无活动"),
            ]
            .spacing(6),
        )
        .width(230)
        .height(Fill)
        .padding(10)
        .style(surface)
        .into()
    }
}

impl App {
    pub fn special_view(&self) -> Ui<'_> {
        let panel = &self.special;
        let mut body = Column::new().spacing(15);
        match panel.tool {
            Tool::MiniGame => {
                body = body.push(title("小游戏")).push(rule::horizontal(1)).push(
                    container(text("暂无可用的小游戏活动").size(16).color(MUTED)).center(Fill),
                );
            }
            Tool::Recruit => {
                let idle = self.run.is_none();
                let busy_elsewhere = self
                    .run
                    .as_ref()
                    .is_some_and(|r| r.operation != Operation::Recognize);
                let opts = self.config.settings.recruit_tool;
                let status = if busy_elsewhere {
                    "当前任务结束后可识别"
                } else {
                    &panel.status
                };
                body = body
                    .push(
                        row![
                            title("公招识别"),
                            space().width(Fill),
                            text(status)
                                .size(13)
                                .color(if panel.error && !busy_elsewhere {
                                    color!(0xff9399)
                                } else {
                                    MUTED
                                })
                                .wrapping(text::Wrapping::WordOrGlyph),
                        ]
                        .align_y(Center)
                        .spacing(10),
                    )
                    .push(
                        text("在游戏中打开空闲招募位，保持 01:00 且未选标签，再点右上角识别。")
                            .size(14),
                    )
                    .push(opts.view(idle))
                    .push(rule::horizontal(1));
                if let Some(report) = &panel.result {
                    let potentials = panel.potentials.as_ref().filter(|_| opts.show_potential);
                    body = body.push(report.view(potentials));
                } else {
                    let label = if panel.error {
                        "请检查连接和游戏画面后重试"
                    } else if !idle && !busy_elsewhere {
                        "正在识别公招标签…"
                    } else {
                        "识别后将在这里显示五个标签、组合保底和候选干员"
                    };
                    body = body.push(container(text(label).size(15).color(MUTED)).center(Fill));
                }
            }
        }
        container(body)
            .width(Fill)
            .height(Fill)
            .padding(20)
            .style(surface)
            .into()
    }
}

impl Options {
    fn view(self, idle: bool) -> Ui<'static> {
        let check = |label: &str, on| {
            checkbox(on)
                .label(label.to_owned())
                .size(16)
                .text_size(14)
                .spacing(6)
        };
        let select = check("自动选标签", self.auto_select).on_toggle_maybe(idle.then_some(
            move |auto_select| {
                RecruitOptions(Self {
                    auto_select,
                    ..self
                })
            },
        ));
        let mut first = row![container(select).width(142)]
            .spacing(18)
            .align_y(Center);
        for (i, enabled) in self.levels.into_iter().enumerate() {
            first = first.push(check(&format!("{} 星", i + 3), enabled).on_toggle_maybe(
                (idle && self.auto_select).then_some(move |value| {
                    let mut opts = self;
                    opts.levels[i] = value;
                    RecruitOptions(opts)
                }),
            ));
        }
        first = first.push(space().width(Fill)).push(
            check("显示潜能", self.show_potential).on_toggle_maybe(idle.then_some(
                move |show_potential| {
                    RecruitOptions(Self {
                        show_potential,
                        ..self
                    })
                },
            )),
        );
        let timer = check("自动设置时长", self.set_time).on_toggle_maybe(
            idle.then_some(move |set_time| RecruitOptions(Self { set_time, ..self })),
        );
        let mut second = row![container(timer).width(142)]
            .spacing(18)
            .align_y(Center);
        if self.set_time {
            for (i, value) in self.minutes.into_iter().enumerate() {
                let input: Ui = if idle {
                    pick_list(
                        (60..=540)
                            .rev()
                            .step_by(10)
                            .map(Minutes)
                            .collect::<Vec<_>>(),
                        Some(Minutes(value)),
                        move |v| {
                            let mut opts = self;
                            opts.minutes[i] = v.0;
                            RecruitOptions(opts)
                        },
                    )
                    .width(91)
                    .text_size(14)
                    .padding([5, 9])
                    .into()
                } else {
                    text(Minutes(value).to_string()).size(14).width(91).into()
                };
                second = second.push(
                    row![text(format!("{} 星", i + 3)).size(14).color(MUTED), input]
                        .spacing(7)
                        .align_y(Center),
                );
            }
            second = second.push(text("5、6 星固定 09:00").size(13).color(MUTED));
        }
        column![first, second].spacing(12).into()
    }
}

impl Recognition {
    fn view<'a>(&'a self, potentials: Option<&'a Potentials>) -> Ui<'a> {
        let mut tags = Row::new().spacing(8).align_y(Center);
        for tag in &self.tags {
            let chosen = self.selected.contains(tag);
            tags = tags.push(
                container(text(tag).size(15).color(if chosen { GREEN } else { INK }))
                    .padding([6, 12])
                    .style(move |_| {
                        container::Style::default()
                            .background(if chosen { color!(0x1d3b35) } else { BASE })
                            .border(iced::border::rounded(6))
                    }),
            );
        }
        let (note, tone) = if self.no_permit {
            ("招聘许可不足", color!(0xffc477))
        } else if self.selected.is_empty() {
            ("未自动选标签", MUTED)
        } else {
            ("绿色为已选标签", GREEN)
        };
        tags = tags
            .push(space().width(Fill))
            .push(text(note).size(13).color(tone));
        let mut head = row![
            text(format!("标签组合  ·  {} 组", self.result.len()))
                .font(BOLD)
                .size(15),
            space().width(Fill),
        ]
        .align_y(Center);
        if let Some(data) = potentials {
            head = head.push(
                text(format!("干员潜能  ·  国服游戏日 {}", data.day))
                    .size(12)
                    .color(MUTED),
            );
        }
        let mut rows = Column::new()
            .spacing(12)
            .padding(iced::Padding::ZERO.left(8).right(17));
        for (i, combo) in self.result.iter().enumerate() {
            if i > 0 {
                rows = rows.push(rule::horizontal(1));
            }
            rows = rows.push(combo.view(potentials));
        }
        column![
            tags,
            head,
            scrollable(rows).width(Fill).height(Fill),
            text("保底按 9 小时且标签未被划掉计算。短时招募还可能出现 1、2 星干员。")
                .size(12)
                .color(MUTED)
        ]
        .spacing(12)
        .into()
    }
}

impl Combination {
    fn view(&self, potentials: Option<&Potentials>) -> Ui<'static> {
        let mut candidates = Column::new().spacing(4).width(Fill);
        for level in (1..=6).rev() {
            let names: Vec<_> = self
                .opers
                .iter()
                .filter(|op| op.level == level)
                .map(|op| {
                    if let Some(data) = potentials
                        && (self.level >= 4 || level == 1)
                    {
                        match data.by_id.get(&op.id) {
                            Some(6) => format!("{}（满潜）", op.name),
                            Some(n) => format!("{}（{n}潜）", op.name),
                            None => format!("{}（未持有）", op.name),
                        }
                    } else {
                        op.name.clone()
                    }
                })
                .collect();
            if !names.is_empty() {
                candidates = candidates.push(
                    row![
                        text(format!("{level} 星"))
                            .size(13)
                            .color(rarity(level))
                            .width(34),
                        Row::with_children(
                            names
                                .into_iter()
                                .map(|name| text(name).size(14).color(rarity(level)).into())
                        )
                        .spacing(12)
                        .width(Fill)
                        .wrap()
                        .vertical_spacing(3),
                    ]
                    .spacing(5),
                );
            }
        }
        row![
            column![
                text(format!("{} 星保底", self.level))
                    .font(BOLD)
                    .size(14)
                    .color(rarity(self.level)),
                text(self.tags.join(" + ")).size(14)
            ]
            .spacing(6)
            .width(185),
            candidates
        ]
        .spacing(14)
        .into()
    }
}
