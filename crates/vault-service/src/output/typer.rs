//! Typing into the focused window (105; `[vault.type] enable`, off by
//! default). Port `Typer`; adapter `Wtype` (wtype, the Wayland virtual
//! keyboard; text on stdin, never on the command line). Port
//! `FocusProbe`; adapter `Hyprctl` (`hyprctl -j activewindow`: only the
//! address is read, the rest, titles too, is dropped at parse). `type_into`
//! waits, checks that the window asked for still has the focus, then types.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, bail};

use super::mods::{self, ModifierProbe};
use crate::secret::Secret;

pub trait Typer: Send + Sync {
    fn text(&self, s: &Secret) -> anyhow::Result<()>;
    /// A named key: "Tab", "Return".
    fn key(&self, name: &str) -> anyhow::Result<()>;
}

pub trait FocusProbe: Send + Sync {
    /// The focused window's address (`0x…`), if any.
    fn focused(&self) -> Option<String>;
}

pub struct Wtype;

impl Typer for Wtype {
    fn text(&self, s: &Secret) -> anyhow::Result<()> {
        let mut child = Command::new("wtype")
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("wtype not found")?;
        if let Some(mut i) = child.stdin.take() {
            i.write_all(s.bytes())?;
        }
        if !child.wait()?.success() {
            bail!("wtype failed");
        }
        Ok(())
    }

    fn key(&self, name: &str) -> anyhow::Result<()> {
        let ok = Command::new("wtype")
            .args(["-k", name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context("wtype not found")?
            .success();
        if !ok {
            bail!("wtype failed");
        }
        Ok(())
    }
}

pub struct Hyprctl;

/// The address in `hyprctl -j activewindow`'s output; nothing else is kept.
pub fn parse_address(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("address")?
        .as_str()
        .filter(|a| a.starts_with("0x"))
        .map(str::to_string)
}

impl FocusProbe for Hyprctl {
    fn focused(&self) -> Option<String> {
        let out = Command::new("hyprctl")
            .args(["-j", "activewindow"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        parse_address(&String::from_utf8_lossy(&out.stdout))
    }
}

/// What to type: one secret [Enter], or username Tab password [Enter].
pub enum Keys {
    One(Secret),
    /// The secret, then Enter (autofill's `submit`).
    Submit(Secret),
    Login {
        user: Secret,
        pass: Secret,
        enter: bool,
    },
}

enum Step<'a> {
    Text(&'a Secret),
    Key(&'static str),
}

impl Keys {
    fn steps(&self) -> Vec<Step<'_>> {
        match self {
            Keys::One(s) => vec![Step::Text(s)],
            Keys::Submit(s) => vec![Step::Text(s), Step::Key("Return")],
            Keys::Login { user, pass, enter } => {
                let mut v = vec![Step::Text(user), Step::Key("Tab"), Step::Text(pass)];
                if *enter {
                    v.push(Step::Key("Return"));
                }
                v
            }
        }
    }
}

/// Waits `delay`, then types `keys`, each part only while `window` still
/// has the focus and no modifier is held (checked before every part; a
/// held one is waited for, up to `mods::WAIT`).
pub fn type_into(
    typer: &dyn Typer,
    focus: &dyn FocusProbe,
    held: &dyn ModifierProbe,
    window: &str,
    delay: Duration,
    keys: &Keys,
) -> anyhow::Result<()> {
    if window.is_empty() {
        bail!("no target window");
    }
    std::thread::sleep(delay);
    for (n, step) in keys.steps().into_iter().enumerate() {
        if !mods::wait_free(held, mods::WAIT) {
            if n == 0 {
                return Err(mods::Held.into());
            }
            bail!("a modifier key is held: stopped typing");
        }
        if focus.focused().as_deref() != Some(window) {
            if n == 0 {
                bail!("the window changed: nothing typed");
            }
            bail!("the window changed: stopped typing");
        }
        match step {
            Step::Text(s) => typer.text(s)?,
            Step::Key(k) => typer.key(k)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Rec(Mutex<Vec<String>>);
    impl Typer for Rec {
        fn text(&self, s: &Secret) -> anyhow::Result<()> {
            self.0.lock().unwrap().push(s.expose().into());
            Ok(())
        }
        fn key(&self, name: &str) -> anyhow::Result<()> {
            self.0.lock().unwrap().push(format!("<{name}>"));
            Ok(())
        }
    }
    struct At(Option<String>);
    impl FocusProbe for At {
        fn focused(&self) -> Option<String> {
            self.0.clone()
        }
    }

    #[test]
    fn types_only_into_the_same_window() {
        let t = Rec::default();
        let d = Duration::from_millis(1);
        let login = Keys::Login {
            user: Secret::text("alice".into()),
            pass: Secret::text("pw".into()),
            enter: true,
        };
        type_into(
            &t,
            &At(Some("0xabc".into())),
            &mods::Unknown,
            "0xabc",
            d,
            &login,
        )
        .unwrap();
        assert_eq!(*t.0.lock().unwrap(), ["alice", "<Tab>", "pw", "<Return>"]);
        let t = Rec::default();
        let one = Keys::One(Secret::text("pw".into()));
        assert!(
            type_into(
                &t,
                &At(Some("0xdef".into())),
                &mods::Unknown,
                "0xabc",
                d,
                &one
            )
            .is_err()
        );
        assert!(type_into(&t, &At(None), &mods::Unknown, "0xabc", d, &one).is_err());
        assert!(type_into(&t, &At(Some("0xabc".into())), &mods::Unknown, "", d, &one).is_err());
        assert!(t.0.lock().unwrap().is_empty());
        let t = Rec::default();
        let pw = Keys::Submit(Secret::text("pw".into()));
        type_into(
            &t,
            &At(Some("0xabc".into())),
            &mods::Unknown,
            "0xabc",
            d,
            &pw,
        )
        .unwrap();
        assert_eq!(*t.0.lock().unwrap(), ["pw", "<Return>"]);
    }

    /// The focus leaves halfway: the rest is not typed.
    #[test]
    fn checks_the_focus_before_every_part() {
        struct Leaves(Mutex<u32>);
        impl FocusProbe for Leaves {
            fn focused(&self) -> Option<String> {
                let mut n = self.0.lock().unwrap();
                *n += 1;
                (*n <= 2).then(|| "0xabc".into())
            }
        }
        let t = Rec::default();
        let login = Keys::Login {
            user: Secret::text("alice".into()),
            pass: Secret::text("pw".into()),
            enter: true,
        };
        let r = type_into(
            &t,
            &Leaves(Mutex::new(0)),
            &mods::Unknown,
            "0xabc",
            Duration::ZERO,
            &login,
        );
        assert!(r.is_err());
        assert_eq!(*t.0.lock().unwrap(), ["alice", "<Tab>"]);
    }

    /// A modifier down for ever: nothing typed, the error says so.
    #[test]
    fn never_types_while_a_modifier_is_held() {
        struct Down;
        impl ModifierProbe for Down {
            fn held(&self) -> Option<bool> {
                Some(true)
            }
        }
        let t = Rec::default();
        let one = Keys::One(Secret::text("pw".into()));
        let at = At(Some("0xabc".into()));
        let r = type_into(&t, &at, &Down, "0xabc", Duration::ZERO, &one);
        assert!(r.unwrap_err().is::<mods::Held>());
        assert!(t.0.lock().unwrap().is_empty());
    }

    #[test]
    fn address_only() {
        let j = r#"{"address":"0x55d1","title":"secret window title","class":"firefox","pid":7}"#;
        assert_eq!(parse_address(j).as_deref(), Some("0x55d1"));
        assert_eq!(parse_address("{}"), None);
        assert_eq!(parse_address("not json"), None);
    }
}
