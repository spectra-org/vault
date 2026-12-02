//! The clipboard (105). Port `Clipboard`; adapter `WlCopy`: `wl-copy
//! --sensitive` (the password-manager hint: clipboard managers that honour
//! it keep no copy) with the secret on stdin, never on the command line.
//! Clearing only happens when the clipboard still holds what we put there
//! (compared by hash; the hash is all we keep).

use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, bail};
use sha2::{Digest, Sha256};

use crate::secret::Secret;

pub type Fingerprint = [u8; 32];

pub fn fingerprint(s: &[u8]) -> Fingerprint {
    Sha256::digest(s).into()
}

pub trait Clipboard: Send + Sync {
    fn copy(&self, s: &Secret) -> anyhow::Result<()>;
    /// What is on the clipboard now, hashed (`None`: nothing or unreadable).
    fn current(&self) -> Option<Fingerprint>;
    fn clear(&self) -> anyhow::Result<()>;
}

/// Clears when the clipboard still holds `ours`. True when it did.
pub fn clear_if_ours(c: &dyn Clipboard, ours: &Fingerprint) -> bool {
    c.current().is_some_and(|f| f == *ours) && c.clear().is_ok()
}

pub struct WlCopy;

fn run(args: &[&str], input: Option<&[u8]>) -> anyhow::Result<Vec<u8>> {
    let mut child = Command::new(args[0])
        .args(&args[1..])
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("{} not found", args[0]))?;
    if let (Some(data), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(data)?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("{} failed", args[0]);
    }
    Ok(out.stdout)
}

impl Clipboard for WlCopy {
    fn copy(&self, s: &Secret) -> anyhow::Result<()> {
        run(
            &["wl-copy", "--sensitive", "--type", "text/plain"],
            Some(s.bytes()),
        )
        .map(|_| ())
    }

    fn current(&self) -> Option<Fingerprint> {
        let mut out = run(&["wl-paste", "--no-newline", "--type", "text/plain"], None).ok()?;
        let f = fingerprint(&out);
        zeroize::Zeroize::zeroize(&mut out);
        Some(f)
    }

    fn clear(&self) -> anyhow::Result<()> {
        run(&["wl-copy", "--clear"], None).map(|_| ())
    }
}

/// In memory, for tests.
#[derive(Default)]
pub struct FakeClipboard {
    pub text: std::sync::Mutex<Option<String>>,
}

impl Clipboard for FakeClipboard {
    fn copy(&self, s: &Secret) -> anyhow::Result<()> {
        *self.text.lock().unwrap() = Some(s.expose().to_string());
        Ok(())
    }
    fn current(&self) -> Option<Fingerprint> {
        self.text
            .lock()
            .unwrap()
            .as_ref()
            .map(|t| fingerprint(t.as_bytes()))
    }
    fn clear(&self) -> anyhow::Result<()> {
        *self.text.lock().unwrap() = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clears_only_its_own() {
        let c = FakeClipboard::default();
        let s = Secret::text("pw".into());
        c.copy(&s).unwrap();
        let f = fingerprint(s.bytes());
        assert!(clear_if_ours(&c, &f));
        assert_eq!(*c.text.lock().unwrap(), None);
        c.copy(&s).unwrap();
        *c.text.lock().unwrap() = Some("something else the user copied".into());
        assert!(!clear_if_ours(&c, &f));
        assert!(c.text.lock().unwrap().is_some());
    }
}
