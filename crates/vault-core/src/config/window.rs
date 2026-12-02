//! The Passwords app's window (`[window]`), as music and
//! calendar: how it opens and what closing does.

use serde::Deserialize;

/// How the window opens the first time on a monitor.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    /// Floating, centred, about 1760x1040 (at most 80 % of the monitor).
    #[default]
    Float,
    /// Hyprland places it.
    Tile,
    /// Spectra adds nothing (your window rules).
    Rules,
}

/// What closing the window does.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Close {
    /// Hides it: the process stays, reopening is instant.
    #[default]
    Hide,
    /// Ends the app process.
    Quit,
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Window {
    /// How it opens (it reopens as left per monitor, except with "rules").
    pub window: Placement,
    /// What closing it does.
    pub close: Close,
}

impl Window {
    pub fn info(&self) -> crate::model::WindowInfo {
        crate::model::WindowInfo {
            window: match self.window {
                Placement::Float => "float",
                Placement::Tile => "tile",
                Placement::Rules => "rules",
            }
            .into(),
            close: match self.close {
                Close::Hide => "hide",
                Close::Quit => "quit",
            }
            .into(),
        }
    }
}
