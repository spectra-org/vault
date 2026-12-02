//! The fill key as Hyprland has it bound (121), for the bubble's hint:
//! `hyprctl -j binds`, the bind of `spectra:passwords_fill`. A hyprlang
//! bind says so in `dispatcher`/`arg`; a Lua bind (0.57) reports
//! `HL.Dispatcher(global)` and a Lua ref number instead, so it is found by
//! its description (`opts.description = "spectra:passwords_fill"`).
//! Only those fields are read.

use std::process::{Command, Stdio};

pub const GLOBAL: &str = "spectra:passwords_fill";

/// Hyprland's modifier bits, in the order they are shown.
const MODS: [(u32, &str); 4] = [(64, "SUPER"), (4, "CTRL"), (8, "ALT"), (1, "SHIFT")];

/// "SUPER SHIFT P" from a modmask and a key.
pub fn words(modmask: u32, key: &str) -> String {
    let mut w: Vec<&str> = MODS
        .iter()
        .filter(|(bit, _)| modmask & bit != 0)
        .map(|(_, n)| *n)
        .collect();
    w.push(key);
    w.join(" ")
}

fn is_fill(b: &serde_json::Value) -> bool {
    let s = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or_default();
    let d = s("dispatcher");
    let by_arg = d == "global" && s("arg").trim() == GLOBAL;
    // A Lua bind may also wrap the dispatch in its own function.
    let lua = d == "global" || d == "HL.Dispatcher(global)" || d.starts_with("function");
    by_arg || (lua && s("description").trim() == GLOBAL)
}

/// The key of the first bind of `spectra:passwords_fill` in `hyprctl -j
/// binds`' output; None: not bound (or not found).
pub fn fill_key(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let b = v.as_array()?.iter().find(|b| is_fill(b))?;
    let key = b.get("key")?.as_str().filter(|k| !k.is_empty())?;
    let mods = b.get("modmask").and_then(|m| m.as_u64()).unwrap_or(0);
    Some(words(u32::try_from(mods).unwrap_or(0), key))
}

/// The hint the bubble shows: `hint_key` when set ("" hides it), else
/// the bound key, else none.
pub fn hint(configured: Option<&str>, bound: Option<&str>) -> String {
    match configured {
        Some(k) => k.trim().to_string(),
        None => bound.unwrap_or_default().to_string(),
    }
}

/// Asks Hyprland now (blocking; run off the loop).
pub fn read() -> Option<String> {
    let out = Command::new("hyprctl")
        .args(["-j", "binds"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    fill_key(&String::from_utf8_lossy(&out.stdout))
}

impl crate::service::Core {
    /// Reads the fill key from Hyprland (at the start and after a config
    /// reload); the next bubble shows it.
    pub async fn autofill_read_binds(&self) {
        let key = spectra_rt::spawn_blocking(read).await.unwrap_or(None);
        let mut s = self.autofill.lock().unwrap();
        if s.bound_key != key {
            eprintln!(
                "vault: the fill key is {}",
                key.as_deref()
                    .unwrap_or("not bound (or has no description)")
            );
            s.bound_key = key;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Hyprland 0.57.1 prints them (trimmed to the fields read and a few
    /// others): Lua binds, then a hyprlang one.
    const LUA: &str = r#"[
      {"locked":false,"release":false,"modmask":64,"submap":"","key":"N","keycode":0,
       "description":"","dispatcher":"HL.Dispatcher(global)","arg":"57"},
      {"locked":false,"release":true,"modmask":65,"submap":"","key":"P","keycode":0,
       "has_description":true,"description":"spectra:passwords_fill",
       "dispatcher":"HL.Dispatcher(global)","arg":"84"},
      {"modmask":64,"key":"1","description":"","dispatcher":"function: 0x588b3a606060","arg":"22"}
    ]"#;

    #[test]
    fn a_lua_bind_is_found_by_its_description() {
        assert_eq!(fill_key(LUA).as_deref(), Some("SUPER SHIFT P"));
    }

    #[test]
    fn a_lua_bind_without_a_description_is_not_found() {
        let no_desc = LUA.replace("\"spectra:passwords_fill\"", "\"\"");
        assert_eq!(fill_key(&no_desc), None);
    }

    #[test]
    fn a_hyprlang_bind_is_found_by_its_arg() {
        let j = r#"[{"modmask":72,"key":"F","description":"","dispatcher":"global","arg":"spectra:launcher"},
                    {"modmask":76,"key":"F","description":"","dispatcher":"global","arg":"spectra:passwords_fill"}]"#;
        assert_eq!(fill_key(j).as_deref(), Some("SUPER CTRL ALT F"));
        let other = r#"[{"modmask":64,"key":"F","description":"spectra:passwords_fill","dispatcher":"exec","arg":"x"}]"#;
        assert_eq!(fill_key(other), None, "a description on another dispatcher");
        assert_eq!(fill_key("not json"), None);
        assert_eq!(fill_key("[]"), None);
    }

    #[test]
    fn the_config_overrides_and_empty_hides() {
        assert_eq!(hint(None, Some("SUPER SHIFT P")), "SUPER SHIFT P");
        assert_eq!(hint(Some("CTRL P"), Some("SUPER SHIFT P")), "CTRL P");
        assert_eq!(hint(Some(""), Some("SUPER SHIFT P")), "");
        assert_eq!(hint(None, None), "");
        assert_eq!(words(0, "F12"), "F12");
    }
}
