//! The passkey debug log (`[passkeys] debug = true` or
//! `SPECTRA_VAULT_DEBUG=1`): one line per request and one per reply sent,
//! read back from the reply bytes so it shows what really went out. Never
//! keys, user handles, names or e-mail addresses; a credential id only as
//! its first 6 characters.

use spectra_vault_fido::cbor::{self, Map, as_bytes};
use spectra_vault_fido::cred::{AuthData, flags};
use spectra_vault_fido::ctap2::GetAssertion;

/// Whether the log is on for this request.
pub fn on(cfg_debug: bool) -> bool {
    cfg_debug || std::env::var_os("SPECTRA_VAULT_DEBUG").is_some_and(|v| v == "1")
}

/// `<what> -> status 0xNN` for requests other than the two signing ones.
pub fn status(on: bool, what: &str, reply: &[u8]) {
    if on {
        eprintln!(
            "vault: passkeys debug: {what} -> status 0x{:02x}",
            reply.first().copied().unwrap_or(0xff)
        );
    }
}

/// The request as it came in.
pub fn request(req: &GetAssertion, found: usize) -> String {
    format!(
        "vault: passkeys debug: get rp={} cdh={}B allow={} up={} uv={} found={found}",
        req.rp_id,
        req.client_data_hash.len(),
        req.allow_list.len(),
        u8::from(req.up),
        u8::from(req.uv),
    )
}

/// The credentials offered in the sheet: id prefix and account each.
pub fn candidates(ids: &[(&str, &str)]) -> String {
    let list: Vec<String> = ids
        .iter()
        .map(|(id, account)| format!("{}…@{account}", id.chars().take(6).collect::<String>()))
        .collect();
    format!(
        "vault: passkeys debug: offered {} [{}]",
        ids.len(),
        list.join(", ")
    )
}

/// The flags byte spelled out.
pub fn flag_names(f: u8) -> String {
    let names = [
        (flags::UP, "UP"),
        (flags::UV, "UV"),
        (flags::BE, "BE"),
        (flags::BS, "BS"),
        (flags::AT, "AT"),
    ];
    let set: Vec<&str> = names
        .iter()
        .filter(|(b, _)| f & b != 0)
        .map(|(_, n)| *n)
        .collect();
    format!("0x{f:02x}[{}]", set.join(" "))
}

/// The reply sent for `credential_id` (the stored string) of `account`.
pub fn reply(credential_id: &str, account: &str, reply: &[u8]) -> String {
    let prefix: String = credential_id.chars().take(6).collect();
    let head = format!("vault: passkeys debug: sent cred={prefix}… account={account}");
    let Some((0, body)) = reply.split_first().map(|(s, b)| (*s, b)) else {
        return format!(
            "{head} status=0x{:02x}",
            reply.first().copied().unwrap_or(0xff)
        );
    };
    let Ok(v) = cbor::decode(body) else {
        return format!("{head} (reply does not decode)");
    };
    let Ok(m) = Map::of(&v) else {
        return format!("{head} (reply is not a map)");
    };
    let auth_bytes = m.int_key(2).and_then(|a| as_bytes(a).ok()).unwrap_or(&[]);
    let auth = AuthData::parse(auth_bytes).ok();
    let cred_len = m
        .int_key(1)
        .and_then(|c| Map::of(c).ok())
        .and_then(|c| c.text_key("id").and_then(|id| as_bytes(id).ok()))
        .map_or(0, <[u8]>::len);
    let sig = m.int_key(3).and_then(|s| as_bytes(s).ok()).unwrap_or(&[]);
    // ES256 DER: SEQUENCE { INTEGER r, INTEGER s }, 8 to 72 bytes.
    let der = sig.first() == Some(&0x30) && sig.get(1).map(|l| *l as usize + 2) == Some(sig.len());
    let user = m.int_key(4).and_then(|u| Map::of(u).ok());
    let handle = user
        .as_ref()
        .and_then(|u| u.text_key("id"))
        .and_then(|id| as_bytes(id).ok())
        .is_some_and(|id| !id.is_empty());
    let names = user.as_ref().is_some_and(|u| u.text_key("name").is_some());
    match auth {
        Some(a) => format!(
            "{head} cred_id={cred_len}B auth={}B flags={} counter={} user_handle={} names={} \
             sig={}({}B)",
            auth_bytes.len(),
            flag_names(a.flags),
            a.sign_count,
            if handle { "yes" } else { "no" },
            if names { "yes" } else { "no" },
            if der { "der" } else { "raw" },
            sig.len(),
        ),
        None => format!("{head} (no authenticator data)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_spelled_out() {
        assert_eq!(flag_names(0x1d), "0x1d[UP UV BE BS]");
        assert_eq!(flag_names(0x18), "0x18[BE BS]");
    }

    #[test]
    fn junk_replies_do_not_panic() {
        assert!(reply("abcdefgh", "work", &[0x2e]).ends_with("status=0x2e"));
        assert!(reply("ab", "work", &[]).contains("status=0xff"));
        assert!(reply("abcdefgh", "work", &[0, 0xff]).contains("does not decode"));
    }
}
