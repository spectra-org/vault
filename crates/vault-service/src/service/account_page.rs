//! The accounts page's requests (106), each answered `vault_done` to the
//! asker: add (its sign-in starts), test, sign in (again), answer, cancel,
//! sign out, remove. Those with the master password or a code come only
//! from the sheets app or the CLI (`handle_from` refuses the rest).

use std::sync::Arc;

use spectra_accounts::check::ConnectionTest;
use spectra_accounts::flow::{Form, Input, Purpose};
use spectra_vault_core::accounts::{VaultAccountForm, VaultCheck};
use spectra_vault_core::config::accounts::{KIND, email, server_url, valid_name};
use spectra_vault_core::protocol::{ClientMsg, ServerMsg, trusted};

use super::core::{Core, Reply, keyring_key};
use super::signin::Res;
use crate::accounts::flow::BitwardenFlow;
use crate::bitwarden::check::BitwardenTest;

fn kit_form(name: &str, url: &str, mail: &str, password: Option<&str>) -> Form {
    let mut f = Form {
        kind: KIND.into(),
        name: name.into(),
        purpose: Purpose::Login,
        ..Default::default()
    };
    f.fields.insert("url".into(), url.into());
    f.fields.insert("email".into(), mail.into());
    if let Some(p) = password.filter(|p| !p.is_empty()) {
        f.secrets.insert("password".into(), p.into());
    }
    f
}

pub(crate) fn msg_type(m: &ClientMsg) -> String {
    serde_json::to_value(m)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(String::from))
        .unwrap_or_default()
}

impl Core {
    /// A client's message, by who sent it (`hello`'s `client`): the
    /// master password, PINs and codes only from the sheets app or the CLI.
    pub async fn handle_from(self: &Arc<Self>, client: &str, msg: ClientMsg, reply: Reply) {
        if msg.is_secret() && !trusted(client) {
            let t = msg_type(&msg);
            eprintln!(
                "vault: refused {t} from client {client:?} (only the sheets app, the Passwords app or the CLI)"
            );
            let out = match msg {
                ClientMsg::AccountAdd { req, .. }
                | ClientMsg::AccountLogin { req, .. }
                | ClientMsg::AccountAnswer { req, .. } => ServerMsg::VaultDone {
                    req,
                    ok: false,
                    error: Some("not_allowed".into()),
                },
                _ => ServerMsg::Failed {
                    op: t,
                    error: "not allowed from this client: use the vault's own sheet or the CLI"
                        .into(),
                },
            };
            let _ = reply.send(out);
            return;
        }
        self.handle(msg, reply).await
    }

    /// One `account_*` request; `handle` sends them here.
    pub async fn account_msg(self: &Arc<Self>, m: ClientMsg, reply: Reply) {
        let (req, r) = match m {
            ClientMsg::AccountAdd { req, form } => (req, self.account_add(&form)),
            ClientMsg::AccountTest { req, account, form } => {
                (req, self.account_test(account, form))
            }
            ClientMsg::AccountLogin { req, account, form } => {
                (req, self.account_login(&account, form))
            }
            ClientMsg::AccountAnswer {
                req,
                code,
                field,
                secret,
                choice,
            } => {
                let i = match (code, field.zip(secret), choice) {
                    (Some(c), _, _) => Some(Input::Code(c)),
                    (_, Some((field, value)), _) => Some(Input::Secret { field, value }),
                    (_, _, Some(c)) => Some(Input::Choose(c)),
                    _ => None,
                };
                (
                    req,
                    i.ok_or("bad_request").and_then(|i| self.signin_answer(i)),
                )
            }
            ClientMsg::AccountCancel { req } => {
                self.signin_cancel();
                (req, Ok(()))
            }
            ClientMsg::AccountLogout { req, account } => (req, self.sign_out(&account).await),
            ClientMsg::AccountRemove { req, account } => (req, self.remove_account(&account).await),
            _ => return,
        };
        let _ = reply.send(ServerMsg::VaultDone {
            req,
            ok: r.is_ok(),
            error: r.err().map(Into::into),
        });
    }

    fn account_add(self: &Arc<Self>, f: &VaultAccountForm) -> Res {
        if !matches!(f.kind.as_str(), "" | KIND) {
            return Err("bad_kind");
        }
        let name = f.name.trim();
        if !valid_name(name) {
            return Err("bad_name");
        }
        if self.roster().find(name).is_some() {
            return Err("taken");
        }
        let url = server_url(&f.server).map_err(|_| "bad_url")?;
        let mail = email(&f.email).ok_or("empty")?;
        let flow = BitwardenFlow {
            provider: self.deps.provider.clone(),
            device_id: super::account_ops::new_device_id(),
            rec: None,
            out: Default::default(),
        };
        let form = kit_form(name, &url, &mail, f.password.as_deref());
        self.start_signin(flow, form, true);
        Ok(())
    }

    fn account_login(self: &Arc<Self>, name: &str, f: Option<VaultAccountForm>) -> Res {
        let roster = self.roster();
        let a = roster.find(name).ok_or("not_found")?;
        let flow = BitwardenFlow {
            provider: self.deps.provider.clone(),
            device_id: self.device_id(name),
            rec: None,
            out: Default::default(),
        };
        let pw = f.and_then(|f| f.password);
        let form = kit_form(
            name,
            a.str("url").unwrap_or_default(),
            a.str("email").unwrap_or_default(),
            pw.as_deref(),
        );
        self.start_signin(flow, form, false);
        Ok(())
    }

    fn account_test(self: &Arc<Self>, account: Option<String>, f: Option<VaultAccountForm>) -> Res {
        let (name, url) = match (account, f) {
            (_, Some(f)) => (f.name.trim().to_string(), f.server),
            (Some(n), None) => {
                let url = self
                    .roster()
                    .find(&n)
                    .ok_or("not_found")?
                    .str("url")
                    .unwrap_or_default()
                    .to_string();
                (n, url)
            }
            (None, None) => return Err("bad_request"),
        };
        let round = self
            .accounts
            .check_round
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        *self.accounts.check.lock().unwrap() = Some(VaultCheck {
            account: name.clone(),
            step: "checking".into(),
            ..Default::default()
        });
        self.publish();
        let me = self.clone();
        spectra_rt::spawn(async move {
            let form = kit_form(&name, &url, "", None);
            let o = BitwardenTest.test(&form).await;
            if me
                .accounts
                .check_round
                .load(std::sync::atomic::Ordering::Relaxed)
                == round
            {
                *me.accounts.check.lock().unwrap() = Some(o.view(&name));
                me.publish();
            }
        });
        Ok(())
    }

    /// Signs out: locked, keys, cache, PIN and keyring key gone; the
    /// account stays listed ("Sign in needed").
    pub async fn sign_out(&self, name: &str) -> Res {
        if self.roster().find(name).is_none() && self.vault.lock().unwrap().record(name).is_none() {
            return Err("not_found");
        }
        self.lock(Some(name), "signed out");
        self.finger_forget(Some(name), crate::fingerprint::Why::Forgotten);
        self.vault
            .lock()
            .unwrap()
            .remove(name)
            .map_err(|_| "store")?;
        let _ = self.deps.keyring.delete(&keyring_key(name)).await;
        eprintln!("vault: {name} signed out");
        self.publish();
        Ok(())
    }

    /// Signs out and removes an app account; a declared one: `in_config`.
    pub async fn remove_account(&self, name: &str) -> Res {
        match self.roster().find(name) {
            None => return Err("not_found"),
            Some(a) if a.managed() => return Err("in_config"),
            Some(_) => {}
        }
        self.sign_out(name).await?;
        let store = self.vault.lock().unwrap().store();
        let mut s = store.roster().map_err(|_| "store")?;
        s.remove(name);
        store.set_roster(&s).map_err(|_| "store")?;
        self.roster_changed();
        eprintln!("vault: {name} removed");
        self.publish();
        Ok(())
    }
}
