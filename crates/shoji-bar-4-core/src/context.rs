use std::rc::Rc;

use crate::motion::Motion;
use crate::placement::BarPlacement;
use anti_webui::{
    core::{
        reactive::{Memo, memo},
        view::View,
    },
    shell::Output,
};

pub type Part = Rc<dyn Fn(&Cx) -> View>;

#[derive(Clone, Copy)]
pub struct IslandState {
    pub hovered: Memo<bool>, // read-only: only the frame sets it
    pub active: Memo<bool>,  // highlighted, e.g. while its panel is open
    pub index: usize,        // position in the bar, for staggered entrances
}

#[non_exhaustive]
#[derive(Clone)]
pub struct Cx {
    pub output: Output,
    pub placement: BarPlacement,
    pub motion: Rc<Motion>,
    pub island: IslandState,
}

impl Cx {
    pub fn new(output: Output, placement: BarPlacement, motion: Motion) -> Self {
        Self {
            output,
            placement,
            motion: Rc::new(motion),
            island: IslandState {
                hovered: memo(|| false),
                active: memo(|| false),
                index: 0,
            },
        }
    }

    /// The same context, with another `motion`: for an island that moves in its own way.
    pub fn with_motion(&self, motion: Motion) -> Cx {
        Cx {
            motion: Rc::new(motion),
            ..self.clone()
        }
    }

    pub fn with_island(&self, island: IslandState) -> Cx {
        Cx {
            island,
            ..self.clone()
        }
    }
}

/// A `Part` from a closure, so that `Island::new("id", part(|cx| ...))` needs no `Rc::new`.
pub fn part(f: impl Fn(&Cx) -> View + 'static) -> Part {
    Rc::new(f)
}
