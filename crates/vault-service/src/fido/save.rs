//! Writing a passkey into an account (105 phase 3): the provider writes it
//! to the server through the account's session (`service::write`), which
//! syncs afterwards so items and cache show it.

use crate::service::Core;
use crate::vault::passkey::{Passkey, PasskeyWrite};

pub async fn save(
    core: &Core,
    account: &str,
    item: Option<String>,
    passkey: Passkey,
    replace_all: bool,
) -> anyhow::Result<()> {
    let w = PasskeyWrite {
        item,
        passkey,
        replace_all,
    };
    crate::service::write::write(core, account, move |session, rec, cache| {
        session.save_passkey(rec, cache, &w)
    })
    .await
}
