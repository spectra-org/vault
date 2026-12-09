//! The service's shared state and what each client message does (105).
//! Slow work (KDFs, network, wl-copy, wtype) runs on the blocking pool;
//! the vault mutex is only held for short, in-memory steps.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use spectra_rt::sync::{broadcast, mpsc::UnboundedSender, oneshot, watch};
use spectra_secret::SecretStore;
use spectra_vault_core::config::{Config, Privacy};
use spectra_vault_core::model::VaultInfo;
use spectra_vault_core::protocol::{ClientMsg, Method, ServerMsg};

use crate::lock::Idle;
use crate::output::clipboard::Clipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::vault::provider::{Proof, VaultProvider};
use crate::vault::{Vault, search};

pub type Reply = UnboundedSender<ServerMsg>;

/// The adapters the service runs with (fakes in tests).
pub struct Deps {
    pub provider: Arc<dyn VaultProvider>,
    pub clipboard: Arc<dyn Clipboard>,
    pub typer: Arc<dyn Typer>,
    pub focus: Arc<dyn FocusProbe>,
    pub keyring: Arc<dyn SecretStore>,
    /// Starts the vault's sheets app.
    pub sheets_app: Arc<dyn super::sheets::SheetsApp>,
    /// The fingerprint reader (fprintd; `NoReader` in tests).
    pub reader: Arc<dyn crate::fingerprint::Reader>,
}

pub struct Core {
    pub vault: Arc<Mutex<Vault>>,
    pub cfg: Mutex<Config>,
    pub deps: Deps,
    pub sharing: AtomicBool,
    pub state: watch::Sender<VaultInfo>,
    /// To every client (SSH questions).
    pub events: broadcast::Sender<ServerMsg>,
    pub idle: Mutex<Idle>,
    /// Each account's last sync try.
    pub synced_at: Mutex<HashMap<String, Instant>>,
    pub asks: Mutex<HashMap<u64, oneshot::Sender<(bool, bool)>>>,
    pub next_ask: AtomicU64,
    /// SSH keys allowed without asking, until (None: until the vault locks).
    pub ssh_allowed: Mutex<HashMap<String, Option<Instant>>>,
    /// To the sheets app only (`sheet`, `sheet_gone`).
    pub sheets: broadcast::Sender<ServerMsg>,
    pub sheet_waits: Mutex<super::sheets::Waits>,
    /// Accounts: the roster, the running sign-in, the last test (106).
    pub accounts: super::signin::Accounts,
    /// The Fill hotkey's adapters (Hyprland, AT-SPI; fakes in tests).
    pub fill_ports: Mutex<crate::autofill::Ports>,
    /// LEFT(SHA-256(secret), 16) of the PINs and master passwords that
    /// opened (or were checked against) each open account, in memory only,
    /// forgotten when it locks: what the security key's PIN (TW1) is
    /// compared with, since CTAP hands over only that hash.
    pub secret_hashes: Mutex<HashMap<String, Vec<[u8; 16]>>>,
    /// To the Passwords app only (`accounts_open`).
    pub app: broadcast::Sender<ServerMsg>,
    /// `accounts_open` waits for the next app that connects.
    pub accounts_open: AtomicBool,
    /// `search_open` waits for the next app that connects (the fill key).
    pub search_open: AtomicBool,
    /// The autofill bubble (AF1): the field it is for, the last fill.
    pub autofill: Mutex<crate::autofill::bubble::State>,
    /// The browser extension's sessions (115).
    pub browsers: crate::browser::Browsers,
    /// The user keys held for a finger unlock (`[unlock.fingerprint]`).
    pub fingers: Mutex<crate::fingerprint::HeldKeys>,
}

/// LEFT(SHA-256(secret), 16): CTAP's pinHash.
pub fn secret_hash(secret: &Secret) -> [u8; 16] {
    use sha2::Digest;
    let d = sha2::Sha256::digest(secret.bytes());
    d[..16].try_into().expect("16 bytes")
}

pub fn keyring_key(account: &str) -> String {
    format!("vault/{account}/user-key")
}

fn done(op: &str, note: impl Into<String>) -> ServerMsg {
    ServerMsg::Done {
        op: op.into(),
        note: note.into(),
    }
}

fn failed(op: &str, e: impl std::fmt::Display) -> ServerMsg {
    ServerMsg::Failed {
        op: op.into(),
        error: e.to_string(),
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> anyhow::Result<T> {
    spectra_rt::spawn_blocking(f)
        .await
        .map_err(|_| anyhow!("internal task failed"))
}

impl Core {
    pub fn new(vault: Vault, cfg: Config, deps: Deps) -> Arc<Self> {
        let (state, _) = watch::channel(VaultInfo::default());
        let (events, _) = broadcast::channel(16);
        let (sheets, _) = broadcast::channel(16);
        let core = Arc::new(Self {
            vault: Arc::new(Mutex::new(vault)),
            cfg: Mutex::new(cfg),
            deps,
            sharing: AtomicBool::new(false),
            state,
            events,
            idle: Mutex::default(),
            synced_at: Mutex::default(),
            asks: Mutex::default(),
            next_ask: AtomicU64::new(1),
            ssh_allowed: Mutex::default(),
            sheets,
            sheet_waits: Mutex::default(),
            accounts: Default::default(),
            fill_ports: Mutex::new(crate::autofill::Ports::real()),
            secret_hashes: Mutex::default(),
            app: broadcast::channel(4).0,
            accounts_open: AtomicBool::new(false),
            search_open: AtomicBool::new(false),
            autofill: Mutex::default(),
            browsers: Default::default(),
            fingers: Mutex::default(),
        });
        core.publish();
        core
    }

    pub fn cfg(&self) -> Config {
        self.cfg.lock().unwrap().clone()
    }

    /// Rows and details hide usernames, hosts and codes now.
    pub fn private(&self) -> bool {
        self.sharing.load(Ordering::Relaxed)
            && self.cfg.lock().unwrap().modes.sharing == Privacy::Hidden
    }

    pub fn publish(&self) {
        let cfg = self.cfg();
        let private = self.private();
        let accounts = self.account_infos(private);
        self.state.send_replace(VaultInfo {
            enable: cfg.enable,
            accounts,
            revision: self.vault.lock().unwrap().revision(),
            window: cfg.window.info(),
            autofill: cfg.autofill.enable,
            typing: cfg.typing.enable,
            private,
            ssh: cfg.ssh.enable,
            clear_s: cfg.clipboard.clear_s,
            keyring: cfg.unlock.keyring,
            signin: self.accounts.signin(),
            check: self.accounts.check(),
        });
    }

    pub(crate) fn touch(&self) {
        self.idle.lock().unwrap().touch();
    }

    /// Locks one account or all; forgets SSH allowances.
    pub fn lock(&self, account: Option<&str>, why: &str) {
        let any = self.vault.lock().unwrap().lock(account);
        if any {
            eprintln!("vault: locked ({why})");
            self.ssh_allowed.lock().unwrap().clear();
            let mut h = self.secret_hashes.lock().unwrap();
            match account {
                Some(a) => {
                    h.remove(a);
                }
                None => h.clear(),
            }
            self.publish();
        }
    }

    pub async fn handle(self: &Arc<Self>, msg: ClientMsg, reply: Reply) {
        let out = match msg {
            ClientMsg::Hello { client, .. } => {
                eprintln!("vault: client {client:?}");
                return;
            }
            ClientMsg::Search { query, app, limit } => {
                let private = self.private();
                let v = self.vault.lock().unwrap();
                let items = v.search(
                    &query,
                    &app,
                    private,
                    limit.unwrap_or(search::LIMIT).min(200),
                );
                let codes = if private {
                    Vec::new()
                } else {
                    items
                        .iter()
                        .filter(|r| r.has_totp)
                        .filter_map(|r| v.code(&r.id).map(|c| (r.id.clone(), c)))
                        .collect()
                };
                ServerMsg::Items {
                    query,
                    items,
                    codes,
                }
            }
            ClientMsg::Unlock {
                account,
                secret,
                method,
            } => {
                let secret = Secret::text(secret);
                match self.unlock(&account, secret, method).await {
                    Ok(()) => {
                        let me = self.clone();
                        spectra_rt::spawn(async move { me.sync(&account).await });
                        done("unlock", "")
                    }
                    Err(e) => failed("unlock", format!("{e:#}")),
                }
            }
            ClientMsg::Lock { account, forget } => {
                self.lock(account.as_deref(), "asked");
                if forget {
                    self.finger_forget(account.as_deref(), crate::fingerprint::Why::Forgotten);
                }
                done("lock", "")
            }
            ClientMsg::ScreenLocked => {
                if self.cfg().lock.on_screen_lock {
                    self.lock(None, "screen lock");
                }
                return;
            }
            ClientMsg::Sharing { on } => {
                self.sharing.store(on, Ordering::Relaxed);
                self.publish();
                return;
            }
            ClientMsg::Copy { id, field } => match self.copy(&id, field).await {
                Ok(note) => done("copy", note),
                Err(e) => failed("copy", format!("{e:#}")),
            },
            ClientMsg::Type { id, field, window } => match self.type_(&id, field, window).await {
                Ok(()) => done("type", ""),
                Err(e) => failed("type", format!("{e:#}")),
            },
            ClientMsg::Show { id } => {
                let d = self.vault.lock().unwrap().detail(&id, self.private());
                match d {
                    Some(item) => ServerMsg::Detail {
                        item: Box::new(item),
                    },
                    None => failed("show", "no such item (locked?)"),
                }
            }
            ClientMsg::Reveal { id, field } => {
                if self.private() {
                    failed("reveal", "hidden while the screen is shared")
                } else {
                    match self.vault.lock().unwrap().secret(&id, field) {
                        Ok(s) => {
                            self.touch();
                            ServerMsg::Revealed {
                                id,
                                field,
                                value: s.expose().to_string(),
                            }
                        }
                        Err(e) => failed("reveal", e),
                    }
                }
            }
            ClientMsg::SshAnswer {
                id,
                allow,
                remember,
            } => {
                if let Some(tx) = self.asks.lock().unwrap().remove(&id) {
                    let _ = tx.send((allow, remember));
                }
                let _ = self.events.send(ServerMsg::SshGone { id });
                return;
            }
            ClientMsg::Sync => {
                let names = self.vault.lock().unwrap().names();
                for n in names {
                    self.sync(&n).await;
                }
                done("sync", "")
            }
            ClientMsg::Login {
                name,
                server,
                email,
                password,
                factor,
                code,
                device_otp,
            } => {
                let l = super::account_ops::Login {
                    name,
                    server,
                    email,
                    password: Secret::text(password),
                    factor,
                    code,
                    device_otp,
                };
                self.login(l)
                    .await
                    .unwrap_or_else(|e| failed("login", format!("{e:#}")))
            }
            ClientMsg::Logout { account } => match self.logout(&account).await {
                Ok(()) => done("logout", ""),
                Err(e) => failed("logout", format!("{e:#}")),
            },
            ClientMsg::Pin { account, pin } => {
                match self.set_pin(&account, pin.map(Secret::text)).await {
                    Ok(()) => done("pin", ""),
                    Err(e) => failed("pin", format!("{e:#}")),
                }
            }
            ClientMsg::SheetAnswer { id, answer } => {
                self.sheet_answer(id, answer);
                return;
            }
            ClientMsg::UnlockAsk { account, reason } => {
                let reason = if reason.is_empty() {
                    "Spectra".to_string()
                } else {
                    reason
                };
                match self.unlock_with_sheet(account.as_deref(), &reason).await {
                    Ok(()) => done("unlock", ""),
                    Err(e) => failed("unlock", format!("{e:#}")),
                }
            }
            m @ (ClientMsg::AccountAdd { .. }
            | ClientMsg::AccountTest { .. }
            | ClientMsg::AccountLogin { .. }
            | ClientMsg::AccountAnswer { .. }
            | ClientMsg::AccountCancel { .. }
            | ClientMsg::AccountLogout { .. }
            | ClientMsg::AccountRemove { .. }) => {
                self.account_msg(m, reply).await;
                return;
            }
            m @ (ClientMsg::Library
            | ClientMsg::ItemSave { .. }
            | ClientMsg::ItemDelete { .. }
            | ClientMsg::ItemRestore { .. }
            | ClientMsg::History { .. }
            | ClientMsg::Generate { .. }
            | ClientMsg::AccountsOpen) => {
                self.app_msg(m, reply).await;
                return;
            }
            m @ (ClientMsg::Scope { .. }
            | ClientMsg::ScopeForget { .. }
            | ClientMsg::ScopeSuggest { .. }) => match self.scope_msg(m) {
                Ok(()) => done("scope", ""),
                Err(e) => failed("scope", format!("{e:#}")),
            },
            ClientMsg::Fill => match self.fill().await {
                Ok(note) => done("fill", note),
                Err(e) => failed("fill", format!("{e:#}")),
            },
            // Only from a browser session (`clients` routes them there).
            ClientMsg::BrowserFocus { .. }
            | ClientMsg::BrowserBlur { .. }
            | ClientMsg::BrowserSubmit { .. }
            | ClientMsg::BrowserFilled { .. } => failed(
                "browser",
                "only the browser extension's session sends these",
            ),
            ClientMsg::Quit => return,
        };
        let _ = reply.send(out);
    }

    pub(crate) async fn unlock(
        &self,
        account: &str,
        secret: Secret,
        method: Method,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            method != Method::Fingerprint,
            "a finger unlocks only in the vault's own sheet"
        );
        let from_keyring = secret.is_empty();
        let hash = (!from_keyring).then(|| secret_hash(&secret));
        let rec = self
            .vault
            .lock()
            .unwrap()
            .record(account)
            .ok_or_else(|| anyhow!("no account {account}"))?;
        anyhow::ensure!(
            self.usable(&rec),
            "{account}: sign in first (spectra-vault login {account})"
        );
        let keyring = self.cfg().unlock.keyring;
        let provider = self.deps.provider.clone();
        let session = if from_keyring {
            if !keyring {
                anyhow::bail!("type the master password");
            }
            let key = self
                .deps
                .keyring
                .get(&keyring_key(account))
                .await
                .map_err(|e| anyhow!("keyring: {e}"))?
                .ok_or_else(|| {
                    anyhow!("not in the keyring yet: unlock once with the master password")
                })?;
            let key = Secret::text(key);
            blocking(move || provider.unlock(&rec, Proof::UserKey(&key))).await??
        } else {
            blocking(move || match method {
                Method::Password => provider.unlock(&rec, Proof::Password(&secret)),
                Method::Pin => provider.unlock(&rec, Proof::Pin(&secret)),
                Method::Fingerprint => unreachable!("refused above"),
            })
            .await??
        };
        // Stored after a password or PIN unlock (after a keyring one it is
        // there already): a new secret, the vault's only path that may show
        // the keyring's unlock prompt (111). Reads never prompt.
        let key = (keyring && !from_keyring).then(|| session.user_key());
        // Kept for a finger only after an interactive unlock (never one
        // from the keyring): the master password or PIN came first.
        let finger_key =
            (!from_keyring && self.cfg().unlock.fingerprint.enable).then(|| session.user_key());
        self.vault.lock().unwrap().opened(account, session)?;
        if let Some(h) = hash {
            self.remember_secret(account, h);
        }
        if let Some(k) = finger_key {
            self.finger_arm(account, k);
        }
        if let Some(k) = key
            && let Err(e) =
                spectra_secret::store_new(&*self.deps.keyring, &keyring_key(account), k.expose())
                    .await
        {
            eprintln!("vault: keyring: {e}");
        }
        self.touch();
        eprintln!("vault: {account} unlocked");
        self.publish();
        Ok(())
    }

    /// Syncs one open account (no-op when locked or already syncing).
    pub async fn sync(&self, account: &str) {
        self.synced_at
            .lock()
            .unwrap()
            .insert(account.to_string(), Instant::now());
        let Some((mut session, mut rec, generation)) =
            self.vault.lock().unwrap().take_session(account)
        else {
            return;
        };
        let r = blocking(move || {
            let r = session.sync(&mut rec);
            (session, rec, r)
        })
        .await;
        let Ok((session, rec, result)) = r else {
            return;
        };
        if let Err(e) = &result {
            eprintln!("vault: {account}: sync failed: {e:#}");
        }
        if let Err(e) = self
            .vault
            .lock()
            .unwrap()
            .synced(account, generation, session, rec, result)
        {
            eprintln!("vault: {account}: {e:#}");
        }
        self.publish();
    }

    /// Once a second: idle lock and periodic syncs.
    pub async fn tick(self: &Arc<Self>) {
        let cfg = self.cfg();
        self.finger_tick();
        let open = self.vault.lock().unwrap().any_open();
        if open
            && self
                .idle
                .lock()
                .unwrap()
                .expired(cfg.lock.idle_min, Instant::now())
        {
            self.lock(None, "idle");
            return;
        }
        let every = Duration::from_secs(u64::from(cfg.sync.refresh_min) * 60);
        let due: Vec<String> = {
            let v = self.vault.lock().unwrap();
            let at = self.synced_at.lock().unwrap();
            v.names()
                .into_iter()
                .filter(|n| v.is_open(n) && at.get(n).is_none_or(|t| t.elapsed() >= every))
                .collect()
        };
        for n in due {
            let me = self.clone();
            spectra_rt::spawn(async move { me.sync(&n).await });
        }
    }
}
