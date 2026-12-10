//! The target starts once, on the first unlock of a session, and only with
//! `[session] signed_in_target`; a fake port, never the real user manager.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use spectra_vault_core::protocol::Method;

use super::{SessionTarget, TARGET};
use crate::autofill::field::Focused;
use crate::autofill::tests::rig_with;
use crate::secret::Secret;

#[derive(Default)]
struct Started(Mutex<Vec<String>>);
impl SessionTarget for Started {
    fn start(&self, unit: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(unit.into());
        Ok(())
    }
}

async fn settle(s: &Started, n: usize) {
    for _ in 0..100 {
        if s.0.lock().unwrap().len() >= n {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(10)).await;
    }
    spectra_rt::time::sleep(Duration::from_millis(30)).await;
}

const TWO: &[crate::autofill::tests::FakeAccount<'_>] = &[
    ("personal", crate::autofill::tests::ITEMS, false),
    ("work", "[]", false),
];

#[spectra_rt::test]
async fn first_unlock_starts_the_target_once() {
    let r = rig_with("", "firefox", Focused::default(), TWO).await;
    let s = Arc::new(Started::default());
    r.core.signed_in.set(s.clone());
    r.core
        .unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    settle(&s, 1).await;
    assert_eq!(*s.0.lock().unwrap(), [TARGET]);
    r.core.lock(None, "test");
    r.core
        .unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    r.core
        .unlock("work", Secret::text("pw-work".into()), Method::Password)
        .await
        .unwrap();
    settle(&s, 2).await;
    assert_eq!(s.0.lock().unwrap().len(), 1, "once per session");
}

#[spectra_rt::test]
async fn off_by_config_starts_nothing() {
    let r = rig_with(
        "[session]\nsigned_in_target = false\n",
        "firefox",
        Focused::default(),
        TWO,
    )
    .await;
    let s = Arc::new(Started::default());
    r.core.signed_in.set(s.clone());
    assert!(
        r.core
            .unlock("personal", Secret::text("nope".into()), Method::Password)
            .await
            .is_err()
    );
    r.core
        .unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    settle(&s, 1).await;
    assert!(s.0.lock().unwrap().is_empty(), "off by config");
}

#[spectra_rt::test]
async fn wrong_password_first_then_right() {
    let r = rig_with("", "firefox", Focused::default(), TWO).await;
    let s = Arc::new(Started::default());
    r.core.signed_in.set(s.clone());
    assert!(
        r.core
            .unlock("personal", Secret::text("nope".into()), Method::Password)
            .await
            .is_err()
    );
    settle(&s, 1).await;
    assert!(s.0.lock().unwrap().is_empty(), "not on a failed unlock");
    r.core
        .unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    settle(&s, 1).await;
    assert_eq!(*s.0.lock().unwrap(), [TARGET]);
}
