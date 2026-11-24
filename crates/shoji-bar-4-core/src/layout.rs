//! Combine `Part`s: a row, a column, and the space that pushes the rest apart.

use anti_webui::{
    core::view::{IntoView, div},
    style::Styled,
};

use crate::context::{Part, part};

/// Parts side by side, from left to right, `gap` apart. For a different gap somewhere, nest
/// another row: `row(8.0, [row(4.0, [a, b]), c])`.
pub fn row(gap: f32, parts: impl IntoIterator<Item = Part>) -> Part {
    stack(gap, parts, false)
}

/// Parts one below another, from top to bottom, `gap` apart.
pub fn column(gap: f32, parts: impl IntoIterator<Item = Part>) -> Part {
    stack(gap, parts, true)
}

/// Chooses one of two parts by the placement of the bar, which is only known when it is drawn.
pub fn by_placement(horizontal: Part, vertical: Part) -> Part {
    part(move |cx| {
        if cx.placement.is_vertical() {
            vertical(cx)
        } else {
            horizontal(cx)
        }
    })
}

/// Empty space that grows to fill what is left, so what comes after goes to the far end. It only
/// has room to grow if the row around it is wider than its content: a `row` inside an island is as
/// wide as its parts, so there the spacer does nothing.
pub fn spacer() -> Part {
    part(|_cx| div().flex_1().into_view())
}

fn stack(gap: f32, parts: impl IntoIterator<Item = Part>, vertical: bool) -> Part {
    let parts: Vec<Part> = parts.into_iter().collect();
    part(move |cx| {
        let node = div().flex().items_center().gap(gap);
        let node = if vertical {
            node.flex_col()
        } else {
            node.flex_row()
        };
        node.children(parts.iter().map(|p| p(cx))).into_view()
    })
}
