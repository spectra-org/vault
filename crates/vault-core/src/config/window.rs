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

/// The window's title bar and buttons.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum Decorations {
    /// The window's own minimize, maximize and close in its header on a
    /// floating desktop (KDE, GNOME) and nothing on a tiling one
    /// (Hyprland, sway, niri, river).
    #[default]
    Auto,
    /// Always the window's own buttons (no desktop title bar).
    App,
    /// The desktop's title bar.
    System,
    /// Neither (the header still moves the window, the edges resize).
    None,
}

impl Decorations {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::App => "app",
            Self::System => "system",
            Self::None => "none",
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Window {
    /// How it opens (it reopens as left per monitor, except with "rules").
    pub window: Placement,
    /// What closing it does.
    pub close: Close,
    /// The window's title bar and buttons (`auto`: its own buttons on a
    /// floating desktop, none on a tiling one).
    pub decorations: Decorations,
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
            decorations: self.decorations.as_str().into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, Decorations, parse_vault_toml};

    #[test]
    fn the_window_decorations_default_to_auto() {
        assert_eq!(Config::default().window.decorations, Decorations::Auto);
        let c = parse_vault_toml("[window]\ndecorations = \"system\"\n").unwrap();
        assert_eq!(c.window.decorations, Decorations::System);
        assert_eq!(c.window.info().decorations, "system");
        assert!(parse_vault_toml("[window]\ndecorations = \"both\"\n").is_err());
    }
}
