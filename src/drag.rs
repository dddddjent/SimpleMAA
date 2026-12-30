use crate::{Message, ui::BLUE};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer,
        widget::{Tree, tree},
    },
    keyboard, mouse, touch,
    widget::Column,
    window,
};

pub fn sortable(rows: Column<'_, Message>, idle: bool) -> Element<'_, Message> {
    Element::new(Sortable { rows, idle })
}

struct Sortable<'a> {
    rows: Column<'a, Message>,
    idle: bool,
}

#[derive(Clone, Copy)]
struct Press {
    from: usize,
    origin: Point,
    dragging: bool,
}

type State = Option<Press>;

// Scrollable translates the cursor and viewport to the same coordinates as the rows.
fn gap(layout: Layout<'_>, y: f32) -> usize {
    layout
        .children()
        .take_while(|row| y >= row.bounds().center_y())
        .count()
}

impl Widget<Message, Theme, Renderer> for Sortable<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::None)
    }

    fn children(&self) -> Vec<Tree> {
        self.rows.children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.rows.diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.rows.size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.rows.layout(tree, renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        // Checkboxes consume their own presses before row selection or dragging.
        self.rows.update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        let state = tree.state.downcast_mut::<State>();
        let point = cursor.position_over(*viewport);
        let hovered = || {
            layout
                .children()
                .position(|row| cursor.is_over(row.bounds()))
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if !shell.is_event_captured()
                    && let Some((from, origin)) = hovered().zip(point)
                {
                    *state = Some(Press {
                        from,
                        origin,
                        dragging: false,
                    });
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.idle => {
                if let Some(press) = state {
                    press.dragging |= point.is_some_and(|p| press.origin.distance(p) >= 4.);
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if let Some(press) = state.take() {
                    let from = press.from;
                    if press.dragging
                        && self.idle
                        && let Some(p) = point
                    {
                        let gap = gap(layout, p.y);
                        let to = gap - usize::from(gap > from);
                        if from != to {
                            shell.publish(Message::Reorder { from, to });
                        }
                    } else if !press.dragging && hovered() == Some(from) {
                        shell.publish(Message::Select(from));
                    }
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Window(window::Event::RedrawRequested(_)) if self.idle => {
                if state.is_some_and(|p| p.dragging)
                    && let Some(p) = point
                {
                    let offset = viewport.y - layout.bounds().y;
                    let max = (layout.bounds().height - viewport.height).max(0.);
                    let dy = if p.y < viewport.y + 22. {
                        -4.
                    } else if p.y > viewport.y + viewport.height - 22. {
                        4.
                    } else {
                        0.
                    };
                    let y = (offset + dy).clamp(0., max);
                    if y != offset {
                        shell.publish(Message::ScrollQueue(y));
                        shell.request_redraw();
                    }
                }
            }
            Event::Window(window::Event::Unfocused)
            | Event::Touch(touch::Event::FingerLost { .. })
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if state.take().is_some() => shell.request_redraw(),
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if tree
            .state
            .downcast_ref::<State>()
            .is_some_and(|p| p.dragging)
        {
            return mouse::Interaction::Grabbing;
        }
        let interaction = self
            .rows
            .mouse_interaction(tree, layout, cursor, viewport, renderer);
        if interaction == mouse::Interaction::None
            && layout.children().any(|r| cursor.is_over(r.bounds()))
        {
            if self.idle {
                mouse::Interaction::Grab
            } else {
                mouse::Interaction::Pointer
            }
        } else {
            interaction
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.rows
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
        if let Some(press) = tree.state.downcast_ref::<State>()
            && press.dragging
            && let Some(p) = cursor.position_over(*viewport)
        {
            let source = layout.child(press.from).bounds();
            renderer.fill_quad(
                renderer::Quad {
                    bounds: source,
                    border: iced::border::rounded(6),
                    ..Default::default()
                },
                BLUE.scale_alpha(0.25),
            );
            let slot = gap(layout, p.y);
            let y = if slot == layout.children().len() {
                layout.bounds().y + layout.bounds().height - 2.
            } else {
                layout.child(slot).bounds().y - f32::from(slot > 0) * 2.
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        y,
                        height: 2.,
                        ..source
                    },
                    ..Default::default()
                },
                BLUE,
            );
        }
    }
}
