//! One short line per autofill decision at the normal log level (the
//! journal): a bubble shown or not and why, what the fill key did, how a
//! fill and its code went. Window classes, field kinds, account names and
//! counts only: never a page host or address, a user name, an item name
//! or a window title (`SPECTRA_VAULT_DEBUG` adds the per-focus details).

use spectra_vault_core::sheet::Sheet;

use super::bubble::Target;

pub fn line(msg: std::fmt::Arguments) {
    eprintln!("vault: autofill: {msg}");
}

/// `zen-beta username (page)`.
pub fn field(t: &Target) -> String {
    format!(
        "{} {} ({})",
        t.window.class,
        t.field.word(),
        if t.host.is_some() { "page" } else { "no page" }
    )
}

/// What a bubble offers: `2 logins, 3 more, unlock personal`.
pub fn offers(s: &Sheet) -> String {
    let Sheet::Autofill {
        choices,
        more,
        unlock,
        locked,
        code,
        confirm,
        expanded,
        all,
        ..
    } = s
    else {
        return "another sheet".into();
    };
    if !locked.is_empty() {
        return format!("the unlock of {locked}");
    }
    if confirm.is_some() {
        return "the question for a login of another site".into();
    }
    if code.is_some() {
        return "the code".into();
    }
    let mut parts = vec![format!(
        "{} login{}",
        choices.len(),
        if choices.len() == 1 { "" } else { "s" }
    )];
    if *expanded {
        parts.push(format!("the search over {}", all.len()));
    } else if *more > 0 {
        parts.push(format!("{more} more under Other logins…"));
    }
    if !unlock.is_empty() {
        let names: Vec<&str> = unlock.iter().map(|a| a.name.as_str()).collect();
        parts.push(format!("unlock {}", names.join(", ")));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectra_vault_core::sheet::LockedAccount;

    #[test]
    fn offers_names_counts_and_accounts_only() {
        let s = Sheet::Autofill {
            app: "zen-beta".into(),
            host: "secret.example".into(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            field: "username".into(),
            choices: Vec::new(),
            code: None,
            code_item: String::new(),
            code_id: String::new(),
            locked: String::new(),
            pin: false,
            passkey: String::new(),
            keyboard: false,
            error: String::new(),
            more: 4,
            hint: String::new(),
            unlock: vec![LockedAccount {
                name: "personal".into(),
                pin: false,
            }],
            expanded: false,
            all: Vec::new(),
            suggest: String::new(),
            confirm: None,
            finger: None,
        };
        let o = offers(&s);
        assert_eq!(o, "0 logins, 4 more under Other logins…, unlock personal");
        assert!(!o.contains("secret"));
    }
}
