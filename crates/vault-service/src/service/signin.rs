//! Accounts in the service (106): the roster (vault.toml's accounts
//! merged with the app's), what clients see of each, and the running
//! sign-in (the kit's `run::start` on the Bitwarden flow; its steps in
//! `state.vault.signin`). A finished sign-in (from the flow or the CLI's
//! `login`) is kept by `keep_signed_in`: the account in the kit's
//! accounts.json, its keys in its keys.json, open at once.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use spectra_accounts::flow::run::{Run, start};
use spectra_accounts::flow::{FlowError, Form, SignedIn, Step};
use spectra_accounts::store::Stored;
use spectra_accounts::{Declared, Fields};
use spectra_rt::sync::mpsc::unbounded_channel;
use spectra_vault_core::accounts::{VaultCheck, VaultSignIn};
use spectra_vault_core::config::{Source, Suggest, accounts as declared};
use spectra_vault_core::model::AccountInfo;

use super::core::Core;
use crate::accounts::flow::{BitwardenFlow, Slot};
use crate::accounts::roster::{Roster, matches};
use crate::vault::provider::{AccountRecord, Session};

pub type Res = Result<(), &'static str>;

struct Running {
    run: Run,
    /// A new account (else one signing in again).
    add: bool,
    slot: Slot,
}

enum Ev {
    Step(u64, Step),
    Done(u64, Result<SignedIn, FlowError>),
}

/// The service's accounts state (in `Core`).
#[derive(Default)]
pub struct Accounts {
    /// "vault.toml" or "config.toml": who manages declared accounts.
    managed_by: Mutex<String>,
    /// The roster and the declared list it was made from.
    roster: Mutex<Option<(Vec<Declared>, Roster)>>,
    running: Mutex<Option<Running>>,
    signin: Mutex<Option<VaultSignIn>>,
    pub(super) check: Mutex<Option<VaultCheck>>,
    round: AtomicU64,
    pub(super) check_round: AtomicU64,
}

impl Accounts {
    pub fn signin(&self) -> Option<VaultSignIn> {
        self.signin.lock().unwrap().clone()
    }

    pub fn check(&self) -> Option<VaultCheck> {
        self.check.lock().unwrap().clone()
    }

    /// Which file manages declared accounts (for the lock's words).
    pub fn set_source(&self, src: &Source) {
        let n = match src {
            Source::App(p) => p
                .file_name()
                .map_or("vault.toml".into(), |f| f.to_string_lossy().into_owned()),
            Source::Spectra(_) => "config.toml".into(),
            Source::Default => String::new(),
        };
        *self.managed_by.lock().unwrap() = n;
    }

    fn managed_by(&self) -> String {
        let m = self.managed_by.lock().unwrap();
        if m.is_empty() {
            "vault.toml".into()
        } else {
            m.clone()
        }
    }
}

impl Core {
    /// The roster now: made again when the config's accounts changed or
    /// after `roster_changed`. Accounts that left it (or whose keys no
    /// longer fit) are locked.
    pub fn roster(&self) -> Roster {
        let want = declared::declared(&self.cfg().accounts);
        if let Some((d, r)) = &*self.accounts.roster.lock().unwrap()
            && *d == want
        {
            return r.clone();
        }
        let store = self.vault.lock().unwrap().store();
        let s = store.roster().unwrap_or_else(|e| {
            eprintln!("vault: {e:#}; no app accounts until it is fixed");
            Default::default()
        });
        let r = Roster::new(&want, &s);
        *self.accounts.roster.lock().unwrap() = Some((want, r.clone()));
        let stale: Vec<String> = {
            let v = self.vault.lock().unwrap();
            v.names()
                .into_iter()
                .filter(|n| v.is_open(n) && !v.record(n).is_some_and(|rec| r.usable(&rec)))
                .collect()
        };
        for n in stale {
            self.lock(Some(&n), "no longer listed");
        }
        r
    }

    pub fn roster_changed(&self) {
        *self.accounts.roster.lock().unwrap() = None;
    }

    /// Listed, and its keys fit it (else it can't be opened).
    pub fn usable(&self, rec: &AccountRecord) -> bool {
        self.roster().usable(rec)
    }

    /// Every listed account as the clients see it.
    pub fn account_infos(&self, private: bool) -> Vec<AccountInfo> {
        let roster = self.roster();
        let keyring = self.cfg().unlock.keyring;
        let v = self.vault.lock().unwrap();
        let open = v.info(private);
        let mut infos = roster.infos(
            &open,
            |n| v.record(n),
            private,
            &self.accounts.managed_by(),
            keyring,
        );
        let cfg = self.cfg().autofill;
        let names: Vec<String> = infos.iter().map(|a| a.name.clone()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let asks = match cfg.suggest {
            Suggest::App => v.scopes().suggestions(&names, cfg.suggest_after),
            Suggest::Bubble => Vec::new(),
        };
        for a in &mut infos {
            a.apps = v.scopes().view(&a.name);
            a.apps.suggest = asks
                .iter()
                .filter(|(_, n)| *n == a.name)
                .map(|(c, _)| c.clone())
                .collect();
        }
        infos
    }

    /// A device id for `name`: its own when it signed in before.
    pub fn device_id(&self, name: &str) -> String {
        self.vault
            .lock()
            .unwrap()
            .record(name)
            .map(|r| r.device_id)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(super::account_ops::new_device_id)
    }

    /// Keeps a finished sign-in: the account in the roster (a new one
    /// added; an app one's server and email updated; a declared one must
    /// match its config), its keys, open. Errors: `taken`, `in_config`
    /// (a declared account's server or email differ), `store`.
    pub async fn keep_signed_in(
        self: &Arc<Self>,
        rec: AccountRecord,
        session: Box<dyn Session>,
        add: bool,
    ) -> Res {
        let name = rec.name.clone();
        let roster = self.roster();
        let store = self.vault.lock().unwrap().store();
        let mut fields = Fields::new();
        fields.insert("url".into(), rec.server.clone().into());
        fields.insert("email".into(), rec.email.clone().into());
        match roster.find(&name) {
            Some(a) if a.managed() => {
                if !matches(a, &rec) {
                    return Err("in_config");
                }
            }
            Some(_) if add => return Err("taken"),
            found => {
                let mut s = store.roster().map_err(|_| "store")?;
                if found.is_some() && s.find(&name).is_some() {
                    s.update(&name, fields);
                } else {
                    s.add(Stored {
                        name: name.clone(),
                        kind: declared::KIND.into(),
                        adopted: false,
                        fields,
                    })?;
                }
                store.set_roster(&s).map_err(|_| "store")?;
                self.roster_changed();
            }
        }
        self.vault
            .lock()
            .unwrap()
            .add(rec, session)
            .map_err(|_| "store")?;
        eprintln!("vault: {name} signed in");
        self.publish();
        let me = self.clone();
        spectra_rt::spawn(async move { me.sync(&name).await });
        Ok(())
    }

    /// Starts a sign-in (a running one is cancelled).
    pub fn start_signin(self: &Arc<Self>, flow: BitwardenFlow, form: Form, add: bool) {
        let round = self.accounts.round.fetch_add(1, Ordering::Relaxed) + 1;
        let slot = flow.out.clone();
        let (tx, mut rx) = unbounded_channel::<Ev>();
        let tx2 = tx.clone();
        let account = form.name.clone();
        let run = start(
            Arc::new(flow),
            form,
            round,
            move |r, s| {
                let _ = tx.send(Ev::Step(r, s));
            },
            move |r, o| {
                let _ = tx2.send(Ev::Done(r, o));
            },
        );
        *self.accounts.running.lock().unwrap() = Some(Running { run, add, slot });
        *self.accounts.signin.lock().unwrap() = Some(VaultSignIn {
            account,
            step: "checking".into(),
            ..Default::default()
        });
        self.publish();
        let me = self.clone();
        spectra_rt::spawn(async move {
            while let Some(ev) = rx.recv().await {
                me.on_signin(ev).await;
            }
        });
    }

    fn current(&self, round: u64) -> bool {
        self.accounts
            .running
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|r| r.run.round == round)
    }

    fn show(&self, s: &Step) {
        if let Some(v) = self.accounts.signin.lock().unwrap().as_mut() {
            v.apply(s);
        }
        self.publish();
    }

    async fn on_signin(self: &Arc<Self>, ev: Ev) {
        match ev {
            Ev::Step(r, s) => {
                if self.current(r) {
                    self.show(&s);
                }
            }
            Ev::Done(r, out) => {
                if !self.current(r) {
                    return;
                }
                let Some(run) = self.accounts.running.lock().unwrap().take() else {
                    return;
                };
                let kept = self.accounts_keep(&run, out).await;
                self.show(&match kept {
                    Ok(server) => Step::Done { server },
                    Err(kind) => Step::Error { kind: kind.into() },
                });
            }
        }
    }

    async fn accounts_keep(
        self: &Arc<Self>,
        run: &Running,
        out: Result<SignedIn, FlowError>,
    ) -> Result<Option<String>, &'static str> {
        let signed = out.map_err(|e| e.0)?;
        let (rec, session) = run.slot.lock().unwrap().take().ok_or("internal")?;
        self.keep_signed_in(rec, session, run.add).await?;
        Ok(signed.server)
    }

    /// Passes the user's answer to the running sign-in.
    pub fn signin_answer(&self, i: spectra_accounts::flow::Input) -> Res {
        match &*self.accounts.running.lock().unwrap() {
            Some(r) if r.run.answer(i) => Ok(()),
            _ => Err("bad_request"),
        }
    }

    /// Cancels the running sign-in (its step leaves the state).
    pub fn signin_cancel(&self) {
        self.accounts.running.lock().unwrap().take();
        self.accounts.signin.lock().unwrap().take();
        self.publish();
    }
}
