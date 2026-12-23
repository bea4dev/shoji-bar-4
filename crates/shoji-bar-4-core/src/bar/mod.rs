//! The bar along an edge of every output: the launcher and the workspaces at the start, the window
//! with the keyboard and the clock in the middle, and what is playing, the tray and the state of the
//! system at the end. Each group floats in an island of its own, on a pane of frosted glass that is
//! all of the bar. Vertical bars use compact icons and stack the clock.

use std::cell::Cell;

use crate::bar::island::Island;
use crate::context::Cx;
use crate::motion::Motion;
use crate::placement::BarPlacement;
use crate::theme::{TextStyle, colors};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;

pub mod clock;
pub mod island;
pub mod launcher;
pub mod media;
pub mod status;
pub mod tray;
pub mod window;
pub mod workspaces;

pub use status::{battery_icon, wifi_icon};
pub use window::{Focused, focused_island};
pub use workspaces::{Ws, workspaces_island};

/// The size of the words in the bar: smaller than Material's titles, as a bar is.
pub(crate) const BAR_TEXT: TextStyle = TextStyle {
    size: 13.0,
    line_height: 18.0,
    letter_spacing: 0.1,
    weight: 500,
};

/// The islands of the bar, in three sections. A shell writes its own, or starts from another and
/// changes it by the `id` of its islands:
///
/// ```no_run
/// use shoji_bar_4_core::bar::{Bar, clock, status};
///
/// let bar = Bar::new()
///     .center([clock::island().into()])
///     .insert_after("clock", status::island())
///     .replace("clock", clock::island().on_click(|_| {}))
///     .remove("status");
/// ```
#[derive(Clone, Default)]
pub struct Bar {
    pub left: Vec<Island>,
    pub center: Vec<Island>,
    pub right: Vec<Island>,
    /// How the islands move, unless one has a motion of its own.
    pub motion: Motion,
}

impl Bar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens the bar on `output`, and keeps it up to date with the placement.
    pub fn open(&self, output: Output) {
        crate::shell_layer::wayland::open_bar(self.clone(), output);
    }

    /// How the islands of the bar move; `Motion::default()` if it is not set.
    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = motion;
        self
    }

    #[track_caller]
    pub fn left(mut self, islands: impl IntoIterator<Item = Island>) -> Self {
        self.left = admit(islands, [&self.center, &self.right]);
        self
    }

    #[track_caller]
    pub fn center(mut self, islands: impl IntoIterator<Item = Island>) -> Self {
        self.center = admit(islands, [&self.left, &self.right]);
        self
    }

    #[track_caller]
    pub fn right(mut self, islands: impl IntoIterator<Item = Island>) -> Self {
        self.right = admit(islands, [&self.left, &self.center]);
        self
    }

    /// Where the island with this `id` is: its section and its place in it.
    fn find(&mut self, id: &str) -> Option<(&mut Vec<Island>, usize)> {
        [&mut self.left, &mut self.center, &mut self.right]
            .into_iter()
            .find_map(|section| {
                let at = section.iter().position(|island| island.id == id)?;
                Some((section, at))
            })
    }

    /// Whether an island with this `id` is in the bar already.
    fn has(&mut self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// Puts `island` right before the island called `id`, in the same section.
    #[track_caller]
    pub fn insert_before(self, id: &str, island: impl Into<Island>) -> Self {
        self.insert(id, island.into(), 0)
    }

    /// Puts `island` right after the island called `id`, in the same section.
    #[track_caller]
    pub fn insert_after(self, id: &str, island: impl Into<Island>) -> Self {
        self.insert(id, island.into(), 1)
    }

    /// `offset` is 0 to go before the island called `id` and 1 to go after it.
    #[track_caller]
    fn insert(mut self, id: &str, island: Island, offset: usize) -> Self {
        if !self.has(id) {
            unfit(&format!("there is no island with the id `{id}`"));
        } else if self.has(&island.id) {
            unfit(&format!("the id `{}` is already in the bar", island.id));
        } else if let Some((section, at)) = self.find(id) {
            section.insert(at + offset, island);
        }
        self
    }

    /// Takes the place of the island called `id`. The new island can have any id that is not of
    /// another island of the bar.
    #[track_caller]
    pub fn replace(mut self, id: &str, island: impl Into<Island>) -> Self {
        let island = island.into();
        if !self.has(id) {
            unfit(&format!("there is no island with the id `{id}`"));
        } else if island.id != id && self.has(&island.id) {
            unfit(&format!("the id `{}` is already in the bar", island.id));
        } else if let Some((section, at)) = self.find(id) {
            section[at] = island;
        }
        self
    }

    /// Takes out the island called `id`.
    #[track_caller]
    pub fn remove(mut self, id: &str) -> Self {
        match self.find(id) {
            Some((section, at)) => {
                section.remove(at);
            }
            None => unfit(&format!("there is no island with the id `{id}`")),
        }
        self
    }
}

/// Warns on stderr of a change that does not fit the bar, with the file and line of the call that
/// asked for it. Whoever calls it, up to the public method, has to be `#[track_caller]`.
#[track_caller]
fn unfit(why: &str) {
    let at = std::panic::Location::caller();
    eprintln!("shoji-bar-4: {at}: {why}, the bar is left as it was.");
}

/// The islands of a section, without the ones whose id is already in the bar: in another section
/// (`others`) or earlier in the same list. Each one that is left out is warned of.
#[track_caller]
fn admit(islands: impl IntoIterator<Item = Island>, others: [&[Island]; 2]) -> Vec<Island> {
    let mut admitted: Vec<Island> = Vec::new();
    for island in islands {
        let taken = |other: &Island| other.id == island.id;
        if admitted.iter().any(taken) || others.iter().any(|section| section.iter().any(taken)) {
            unfit(&format!("the id `{}` is already in the bar", island.id));
        } else {
            admitted.push(island);
        }
    }
    admitted
}

/// The bar as it is drawn on `output`: the islands of `bar`, on a pane of frosted glass.
pub fn view(bar: &Bar, output: Output, at: BarPlacement) -> Div {
    let cx = Cx::new(output, at, bar.motion);
    let index = Cell::new(0);
    let draw = |island: &Island| {
        let i = index.get();
        index.set(i + 1);
        island.view(&cx, i)
    };
    let vertical = at.is_vertical();
    let mut root = div()
        .select_none()
        .size_full()
        .relative()
        // Its own stacking context, for the glass to go behind the islands but not behind this.
        .z_index(0)
        .flex()
        .items_center()
        .gap(10.0_f32);
    root = if vertical {
        root.flex_col().px(6.0_f32).py(14.0_f32)
    } else {
        root.flex_row().px(14.0_f32)
    };
    let leading = div().flex().items_center().gap(10.0_f32).flex_1();
    let leading = if vertical {
        leading.flex_col().min_h(0.0)
    } else {
        leading.flex_row().min_w(0.0)
    };
    let trailing = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(10.0_f32)
        .flex_1();
    let trailing = if vertical {
        trailing.flex_col().min_h(0.0)
    } else {
        trailing.flex_row().min_w(0.0)
    };
    root.dyn_style(|s| s.text_color(colors().on_surface))
        // Faint, but enough for the compositor to blur what is behind it: it blurs behind what is
        // at least a quarter opaque.
        .child(
            div()
                .absolute()
                .z_index(-1)
                .inset(0.0)
                .pointer_events_none()
                .dyn_style(|s| s.bg(colors().surface.with_alpha(0.34))),
        )
        .child(
            bar.left
                .iter()
                .fold(leading, |group, island| group.child(draw(island))),
        )
        .children(bar.center.iter().map(|island| draw(island)))
        .child(
            bar.right
                .iter()
                .fold(trailing, |group, island| group.child(draw(island))),
        )
}

#[cfg(test)]
mod tests {

    use crate::context::part;

    use super::*;

    fn island(id: &str) -> Island {
        Island::new(id, part(|_| unreachable!())).into()
    }

    #[test]
    fn the_order_of_the_calls_does_not_matter() {
        let bar = Bar::new()
            .right([island("c")])
            .left([island("a")])
            .center([island("b")]);

        assert_eq!(bar.left[0].id, "a");
        assert_eq!(bar.center[0].id, "b");
        assert_eq!(bar.right[0].id, "c");
    }

    fn ids(section: &[Island]) -> Vec<&str> {
        section.iter().map(|island| island.id.as_str()).collect()
    }

    fn bar() -> Bar {
        Bar::new()
            .left([island("a"), island("b")])
            .right([island("c")])
    }

    #[test]
    fn an_island_goes_before_another_in_its_section() {
        let bar = bar()
            .insert_before("b", island("x"))
            .insert_before("c", island("y"));

        assert_eq!(ids(&bar.left), ["a", "x", "b"]);
        assert_eq!(ids(&bar.right), ["y", "c"]);
    }

    #[test]
    fn an_island_goes_after_another_in_its_section() {
        let bar = bar()
            .insert_after("b", island("x"))
            .insert_after("a", island("y"));

        assert_eq!(ids(&bar.left), ["a", "y", "b", "x"]);
    }

    #[test]
    fn an_island_takes_the_place_of_another() {
        let bar = bar().replace("a", island("x")).replace("c", island("c"));

        assert_eq!(ids(&bar.left), ["x", "b"]);
        assert_eq!(ids(&bar.right), ["c"]);
    }

    #[test]
    fn an_island_is_taken_out() {
        let bar = bar().remove("a");

        assert_eq!(ids(&bar.left), ["b"]);
        assert_eq!(ids(&bar.right), ["c"]);
    }

    #[test]
    fn a_framed_island_goes_in_as_it_is() {
        let framed = || Island::new("x", part(|_| unreachable!()));
        let bar = bar().insert_after("a", framed()).replace("c", framed());

        assert_eq!(ids(&bar.left), ["a", "x", "b"]);
        assert_eq!(ids(&bar.right), ["c"]); // `x` is in the bar already
    }

    #[test]
    fn what_does_not_fit_leaves_the_bar_as_it_was() {
        let bar = bar()
            .insert_before("none", island("x"))
            .insert_after("a", island("c"))
            .replace("a", island("b"))
            .remove("none");

        assert_eq!(ids(&bar.left), ["a", "b"]);
        assert_eq!(ids(&bar.center), [] as [&str; 0]);
        assert_eq!(ids(&bar.right), ["c"]);
    }

    #[test]
    fn a_section_does_not_repeat_an_id_of_the_bar() {
        let bar = Bar::new()
            .center([island("a")])
            .left([island("a"), island("b"), island("b")])
            .right([island("b"), island("c")]);

        assert_eq!(ids(&bar.center), ["a"]);
        assert_eq!(ids(&bar.left), ["b"]);
        assert_eq!(ids(&bar.right), ["c"]);
    }

    #[test]
    fn a_section_can_take_the_ids_it_had() {
        let bar = Bar::new()
            .left([island("a")])
            .left([island("a"), island("b")]);

        assert_eq!(ids(&bar.left), ["a", "b"]);
    }

    #[test]
    fn the_bar_has_its_motion() {
        let slow = Motion {
            going: std::time::Duration::from_secs(3),
            ..Motion::default()
        };
        let bar = Bar::new().motion(slow).left([island("a")]);

        assert_eq!(bar.motion, slow);
    }

    #[test]
    fn an_island_can_move_in_its_own_way() {
        let own = Island::custom("b", part(|_| unreachable!())).motion(Motion::default());
        let framed = Island::new("c", part(|_| unreachable!())).motion(Motion::default());

        assert_eq!(island("a").motion, None); // it follows the bar
        assert_eq!(own.motion, Some(Motion::default()));
        assert_eq!(Island::from(framed).motion, Some(Motion::default()));
    }
}
