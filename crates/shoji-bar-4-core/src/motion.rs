//! How the bar moves: the springs and the times of its animations, in one place, so that a shell
//! can change them. `Motion::default()` is how the shell has always moved.

use std::time::Duration;

use anti_webui::core::animation::Spring;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// How the window island and its titles move: quick, without going past.
    pub flow: Spring,
    /// How long what goes takes to be gone, with room to spare.
    pub going: Duration,
    /// The front edge of the pill of the workspaces, which leads when it goes from one to another.
    pub pill_lead: Spring,
    /// The back edge of the pill, which follows slowly and so stretches it.
    pub pill_trail: Spring,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            flow: Spring::from_ratio(500.0, 1.0),
            going: Duration::from_millis(450),
            pill_lead: Spring::from_ratio(900.0, 0.7),
            pill_trail: Spring::from_ratio(260.0, 0.85),
        }
    }
}
