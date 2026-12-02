//! A secret out of the vault (105): copied (cleared after `[clipboard]
//! clear_s` if the clipboard still holds it) or typed into one window.

use std::sync::Arc;
use std::time::Duration;

use spectra_vault_core::model::Field;

use super::core::{Core, blocking};
use crate::output::clipboard;
use crate::output::typer::{self, Keys};
use crate::vault::field_name;

impl Core {
    pub(crate) async fn copy(self: &Arc<Self>, id: &str, field: Field) -> anyhow::Result<String> {
        let s = self.vault.lock().unwrap().secret(id, field)?;
        self.touch();
        let fp = clipboard::fingerprint(s.bytes());
        let c = self.deps.clipboard.clone();
        blocking(move || c.copy(&s)).await??;
        let clear = self.cfg().clipboard.clear_s;
        if clear > 0 {
            let c = self.deps.clipboard.clone();
            spectra_rt::spawn(async move {
                spectra_rt::time::sleep(Duration::from_secs(clear.into())).await;
                let _ = blocking(move || clipboard::clear_if_ours(c.as_ref(), &fp)).await;
            });
            Ok(format!(
                "{} copied · clears in {clear} s",
                capital(field_name(field))
            ))
        } else {
            Ok(format!("{} copied", capital(field_name(field))))
        }
    }

    pub(crate) async fn type_(&self, id: &str, field: Field, window: String) -> anyhow::Result<()> {
        let cfg = self.cfg();
        anyhow::ensure!(cfg.typing.enable, "typing is off ([vault.type] enable)");
        let enter = cfg.typing.enter && field == Field::Login;
        self.type_into(id, field, window, enter).await
    }

    /// Types without `[type] enable` (autofill), Enter after a login or password with `enter`.
    pub(crate) async fn type_into(
        &self,
        id: &str,
        field: Field,
        window: String,
        enter: bool,
    ) -> anyhow::Result<()> {
        let keys = {
            let v = self.vault.lock().unwrap();
            match field {
                Field::Login => Keys::Login {
                    user: v.secret(id, Field::Username)?,
                    pass: v.secret(id, Field::Password)?,
                    enter,
                },
                Field::Password if enter => Keys::Submit(v.secret(id, Field::Password)?),
                f => Keys::One(v.secret(id, f)?),
            }
        };
        self.touch();
        let (t, f, m) = self.typing_ports();
        let delay = Duration::from_millis(self.cfg().typing.delay_ms.into());
        let _quiet = self.autofill_typing();
        blocking(move || typer::type_into(&*t, &*f, &*m, &window, delay, &keys)).await?
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
