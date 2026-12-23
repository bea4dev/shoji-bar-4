//! shoji-bar-4 as it ships: the bars that arrange the islands of `shoji-bar-4-core`. Another shell
//! can start from them, and change what it wants.

use shoji_bar_4_core::{
    ShellLayout,
    bar::{Bar, clock, launcher, media, status, tray, window, workspaces},
    motion::Motion,
};

/// The stock shell: `default_bar()` in a `ShellLayout`, which is what `run` takes.
pub fn layout() -> ShellLayout {
    ShellLayout { bar: default_bar() }
}

/// A bar with no islands, to build one's own from scratch.
pub fn empty_bar() -> Bar {
    Bar::new()
}

/// How the stock shell moves: `Motion::default()`. A shell starts from it and changes the springs
/// it wants, then gives it to `Bar::motion`.
pub fn motion() -> Motion {
    Motion::default()
}

/// The bar of the shell as it ships: the launcher, the workspaces and the window at the start, the
/// clock in the middle, and what is playing, the tray and the state of the system at the end.
pub fn default_bar() -> Bar {
    Bar::new()
        .motion(motion())
        .left([launcher::island(), workspaces::island(), window::island()])
        .center([clock::island().into()])
        .right([media::island(), tray::island(), status::island().into()])
}
