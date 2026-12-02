//! Port `WindowProbe`: the focused window, from Hyprland (adapter
//! `HyprWindow`: `hyprctl -j activewindow`). Only its address, class and
//! process id are read; the title and everything else are dropped at parse
//! (009), as output/typer.rs's focus check does.

use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window {
    /// Hyprland's address (`0x…`): typing checks it still has the focus.
    pub address: String,
    /// The app id / class (`firefox`, `org.gnome.Forge`).
    pub class: String,
    pub pid: u32,
    /// Where it is: the top-left corner in the compositor's global
    /// logical coordinates, and its size (the autofill bubble's place).
    pub at: (i32, i32),
    pub size: (i32, i32),
}

pub trait WindowProbe: Send + Sync {
    fn active(&self) -> Option<Window>;
    /// Whether window `address` is on a workspace shown now (its monitor's
    /// active one, or the special one open over it). None: can't tell.
    fn visible(&self, _address: &str) -> Option<bool> {
        None
    }
}

/// The workspaces shown now, from `hyprctl -j monitors`: per monitor the
/// open special one, else the active one.
fn shown_workspaces(monitors: &serde_json::Value) -> Vec<i64> {
    let id = |m: &serde_json::Value, k: &str| m.get(k)?.get("id")?.as_i64().filter(|i| *i != 0);
    monitors
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| id(m, "specialWorkspace").or_else(|| id(m, "activeWorkspace")))
        .collect()
}

/// Whether `address` (in `hyprctl -j clients`) is mapped, not hidden and on
/// a shown workspace. Only those fields are read (no titles).
pub fn parse_visible(clients: &str, monitors: &str, address: &str) -> Option<bool> {
    let clients: serde_json::Value = serde_json::from_str(clients).ok()?;
    let monitors: serde_json::Value = serde_json::from_str(monitors).ok()?;
    let shown = shown_workspaces(&monitors);
    let Some(c) = clients
        .as_array()?
        .iter()
        .find(|c| c.get("address").and_then(|a| a.as_str()) == Some(address))
    else {
        return Some(false);
    };
    let flag = |k: &str| c.get(k).and_then(|v| v.as_bool());
    let ws = c.get("workspace")?.get("id")?.as_i64()?;
    Some(flag("mapped") != Some(false) && flag("hidden") != Some(true) && shown.contains(&ws))
}

fn hyprctl_json(what: &str) -> Option<String> {
    let out = Command::new("hyprctl")
        .args(["-j", what])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The address, class and pid of `hyprctl -j activewindow`'s output.
pub fn parse_window(json: &str) -> Option<Window> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let address = v.get("address")?.as_str().filter(|a| a.starts_with("0x"))?;
    let class = v.get("class").and_then(|c| c.as_str()).unwrap_or_default();
    let pid = v
        .get("pid")
        .and_then(|p| p.as_i64())
        .and_then(|p| u32::try_from(p).ok())
        .unwrap_or(0);
    let pair = |k: &str| -> (i32, i32) {
        let a = v.get(k).and_then(|x| x.as_array());
        let n = |i: usize| {
            a.and_then(|a| a.get(i))
                .and_then(|x| x.as_i64())
                .and_then(|x| i32::try_from(x).ok())
                .unwrap_or(0)
        };
        (n(0), n(1))
    };
    Some(Window {
        address: address.to_string(),
        class: class.to_string(),
        pid,
        at: pair("at"),
        size: pair("size"),
    })
}

pub struct HyprWindow;

impl WindowProbe for HyprWindow {
    fn active(&self) -> Option<Window> {
        let out = Command::new("hyprctl")
            .args(["-j", "activewindow"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        parse_window(&String::from_utf8_lossy(&out.stdout))
    }

    fn visible(&self, address: &str) -> Option<bool> {
        parse_visible(
            &hyprctl_json("clients")?,
            &hyprctl_json("monitors")?,
            address,
        )
    }
}

/// A fixed window (tests).
pub struct FixedWindow(pub Option<Window>);

impl WindowProbe for FixedWindow {
    fn active(&self) -> Option<Window> {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_only_on_a_shown_workspace() {
        let mons = r#"[{"activeWorkspace":{"id":2},"specialWorkspace":{"name":""}},
                      {"activeWorkspace":{"id":12},"specialWorkspace":{"id":-98}}]"#;
        let clients = r#"[{"address":"0xa","title":"secret","mapped":true,"hidden":false,"workspace":{"id":2}},
                          {"address":"0xb","mapped":true,"hidden":false,"workspace":{"id":3}},
                          {"address":"0xc","mapped":true,"hidden":false,"workspace":{"id":12}},
                          {"address":"0xd","mapped":true,"hidden":false,"workspace":{"id":-98}},
                          {"address":"0xe","mapped":true,"hidden":true,"workspace":{"id":2}}]"#;
        let v = |a| parse_visible(clients, mons, a);
        assert_eq!(v("0xa"), Some(true));
        assert_eq!(v("0xb"), Some(false), "another workspace");
        assert_eq!(v("0xc"), Some(false), "under the open special workspace");
        assert_eq!(v("0xd"), Some(true));
        assert_eq!(v("0xe"), Some(false), "a hidden group member");
        assert_eq!(v("0xgone"), Some(false));
        assert_eq!(parse_visible("x", mons, "0xa"), None);
    }

    #[test]
    fn address_class_pid_only() {
        let j = r#"{"address":"0x55d1","title":"Inbox — secret","initialTitle":"x","class":"firefox","pid":4242,"at":[10,20],"size":[800,600],"workspace":{"id":1}}"#;
        let w = parse_window(j).unwrap();
        assert_eq!(
            w,
            Window {
                address: "0x55d1".into(),
                class: "firefox".into(),
                pid: 4242,
                at: (10, 20),
                size: (800, 600)
            }
        );
        assert!(!format!("{w:?}").contains("secret"));
        assert_eq!(parse_window("{}"), None);
        assert_eq!(parse_window(r#"{"address":""}"#), None);
        assert_eq!(parse_window("not json"), None);
        assert_eq!(
            parse_window(r#"{"address":"0x1","pid":-1}"#).unwrap().pid,
            0
        );
    }
}
