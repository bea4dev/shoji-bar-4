use std::rc::Rc;

use anti_webui::{
    core::{
        reactive::{memo, signal},
        view::{Div, IntoView, View, div},
    },
    style::{Length, Styled},
};

use crate::{
    context::{Cx, IslandState, Part},
    motion::Motion,
    placement::BarPlacement,
    theme::{colors, elevation},
    ui::pressable,
};

#[derive(Clone)]
pub struct Island {
    pub id: String,
    pub content: Part,
    /// The motion of this island, instead of the one of the bar.
    pub motion: Option<Motion>,
    frame: Option<Frame>,
}

#[derive(Clone, Default)]
struct Frame {
    padding_along: (f32, f32),
    active: Option<Rc<dyn Fn(&Cx) -> bool>>,
    on_click: Option<Rc<dyn Fn(&Cx)>>,
}

/// An island in the frame of the bar, with the settings of the frame still open. It becomes an
/// `Island` with `.into()`.
#[derive(Clone)]
pub struct Framed {
    id: String,
    content: Part,
    motion: Option<Motion>,
    frame: Frame,
}

impl Framed {
    /// The padding along the bar: the first value on a horizontal bar (left and right) and the
    /// second on a vertical one (top and bottom).
    pub fn padding_along(mut self, horizontal_bar: f32, vertical_bar: f32) -> Self {
        self.frame.padding_along = (horizontal_bar, vertical_bar);
        self
    }

    /// When the island is highlighted, e.g. while its panel is open.
    pub fn active(mut self, f: impl Fn(&Cx) -> bool + 'static) -> Self {
        self.frame.active = Some(Rc::new(f));
        self
    }

    /// How this island moves, instead of the motion of the bar.
    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = Some(motion);
        self
    }

    /// What a click on the island does. Only an island with this has the press layer.
    pub fn on_click(mut self, f: impl Fn(&Cx) + 'static) -> Self {
        self.frame.on_click = Some(Rc::new(f));
        self
    }
}

impl From<Framed> for Island {
    fn from(framed: Framed) -> Self {
        Island {
            id: framed.id,
            content: framed.content,
            motion: framed.motion,
            frame: Some(framed.frame),
        }
    }
}

impl Island {
    /// An island in the frame of the bar: a pill with padding, hover, click and highlight.
    #[expect(
        clippy::new_ret_no_self,
        reason = "the settings of the frame are on Framed"
    )]
    pub fn new(id: impl Into<String>, content: Part) -> Framed {
        Framed {
            id: id.into(),
            content,
            motion: None,
            frame: Frame::default(),
        }
    }

    /// An island that draws its own frame: `content` is all of it. It has no frame to set, so
    /// asking for one does not compile:
    ///
    /// ```compile_fail
    /// use shoji_bar_4_core::{bar::island::Island, context::part};
    ///
    /// Island::custom("a", part(|_| todo!())).padding_along(1.0, 2.0);
    /// ```
    pub fn custom(id: impl Into<String>, content: Part) -> Island {
        Island {
            id: id.into(),
            content,
            motion: None,
            frame: None,
        }
    }

    /// How this island moves, instead of the motion of the bar.
    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = Some(motion);
        self
    }

    pub fn view(&self, cx: &Cx, index: usize) -> View {
        // every island knows its place, with a frame or without it
        let cx = match self.motion {
            Some(motion) => cx.with_motion(motion),
            None => cx.clone(),
        };
        let cx = cx.with_island(IslandState { index, ..cx.island });
        let Some(frame) = &self.frame else {
            return (self.content)(&cx); // a custom island draws itself.
        };

        let raw_hover = signal(false);
        let hovered = memo(move || raw_hover.get());
        let active = {
            let (f, cx) = (frame.active.clone(), cx.clone());
            memo(move || f.as_ref().is_some_and(|f| f(&cx)))
        };

        let cx = cx.with_island(IslandState {
            hovered,
            active,
            index,
        });

        let (horizontal, vertical) = frame.padding_along;
        let node = bar_island(cx.placement);
        let node = if cx.placement.is_vertical() {
            node.py(vertical)
        } else {
            node.px(horizontal)
        };
        let node = node
            .on_hover(move |h| raw_hover.set(h))
            .dyn_style(move |s| {
                let c = colors();
                if active.get() {
                    s.bg(c.primary_container).text_color(c.on_primary_container)
                } else {
                    s
                }
            })
            .child((self.content)(&cx));

        match frame.on_click.clone() {
            Some(on_click) => {
                let cx = cx.clone();
                pressable(node.on_click(move |_| on_click(&cx)), |c| c.on_surface).into_view()
            }
            None => node.into_view(),
        }
    }
}

// Aux
pub const VERTICAL_ISLAND: f32 = 40.0;
/// A floating container of the bar: a pill on `surface_container`.
/// How tall an island of the bar is.
pub const ISLAND: f32 = 32.0;

/// A horizontal pill, or a vertical island with its height set by its contents.
pub fn bar_island(at: BarPlacement) -> Div {
    let node = island();
    if at.is_vertical() {
        node.flex_col()
            .w(VERTICAL_ISLAND)
            .h(Length::Auto)
            .rounded(VERTICAL_ISLAND / 2.0)
    } else {
        node
    }
}

pub fn island() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .h(ISLAND)
        .rounded(ISLAND / 2.0)
        .shadows(elevation(1))
        .dyn_style(|s| s.bg(colors().surface_container))
}
