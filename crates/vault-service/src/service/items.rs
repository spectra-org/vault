//! The Passwords app's requests: the list, item writes
//! (save, delete, restore, purge), password history, the generator and
//! "open the accounts page". `handle` sends them here; `handle_from` has
//! already refused those that carry secrets from untrusted clients.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyhow::anyhow;
use spectra_vault_core::library::{HistoryEntry, ItemEdit};
use spectra_vault_core::protocol::{ClientMsg, ServerMsg};

use super::core::{Core, Reply};
use crate::vault::split_id;
use crate::vault::write::{ItemChange, ItemWrite};

fn item_done(req: String, r: anyhow::Result<String>) -> ServerMsg {
    match r {
        Ok(id) => ServerMsg::ItemDone {
            req,
            ok: true,
            id,
            error: None,
        },
        Err(e) => ServerMsg::ItemDone {
            req,
            ok: false,
            id: String::new(),
            error: Some(format!("{e:#}")),
        },
    }
}

/// `<account>:<id>` → (account, id), the id unscoped.
fn split(id: &str) -> anyhow::Result<(String, String)> {
    split_id(id)
        .map(|(a, i)| (a.to_string(), i.to_string()))
        .ok_or_else(|| anyhow!("bad item id"))
}

impl Core {
    pub async fn app_msg(self: &Arc<Self>, m: ClientMsg, reply: Reply) {
        let out = match m {
            ClientMsg::Library => {
                let (items, groups) = self.vault.lock().unwrap().library(self.private());
                ServerMsg::Library { items, groups }
            }
            ClientMsg::ItemSave { req, item } => item_done(req, self.save_item(item).await),
            ClientMsg::ItemDelete { req, id, purge } => {
                let r = match split(&id) {
                    Ok((acc, raw)) => {
                        let w = if purge {
                            ItemWrite::Purge(raw)
                        } else {
                            ItemWrite::Delete(raw)
                        };
                        self.write_item(&acc, w).await.map(|_| id.clone())
                    }
                    Err(e) => Err(e),
                };
                item_done(req, r)
            }
            ClientMsg::ItemRestore { req, id } => {
                let r = match split(&id) {
                    Ok((acc, raw)) => self
                        .write_item(&acc, ItemWrite::Restore(raw))
                        .await
                        .map(|_| id.clone()),
                    Err(e) => Err(e),
                };
                item_done(req, r)
            }
            ClientMsg::History { id } => {
                if self.private() {
                    ServerMsg::Failed {
                        op: "history".into(),
                        error: "hidden while the screen is shared".into(),
                    }
                } else {
                    match self.vault.lock().unwrap().history(&id) {
                        Some(h) => ServerMsg::History {
                            id,
                            entries: h
                                .into_iter()
                                .map(|(date, s)| HistoryEntry {
                                    date,
                                    password: s.expose().to_string(),
                                })
                                .collect(),
                        },
                        None => ServerMsg::Failed {
                            op: "history".into(),
                            error: "no such item (locked?)".into(),
                        },
                    }
                }
            }
            ClientMsg::Generate { req, options } => match crate::generator::generate(&options) {
                Ok((s, bits)) => ServerMsg::Generated {
                    req,
                    value: s.expose().to_string(),
                    bits,
                },
                Err(e) => ServerMsg::Failed {
                    op: "generate".into(),
                    error: format!("{e:#}"),
                },
            },
            ClientMsg::AccountsOpen => {
                // To a running app now; else kept for the next one.
                if self.app.send(ServerMsg::AccountsOpen).is_err() {
                    self.accounts_open.store(true, Ordering::Relaxed);
                }
                ServerMsg::Done {
                    op: "accounts_open".into(),
                    note: String::new(),
                }
            }
            _ => return,
        };
        let _ = reply.send(out);
    }

    pub(crate) async fn save_item(&self, e: ItemEdit) -> anyhow::Result<String> {
        let (account, id) = match &e.id {
            Some(id) => {
                let (a, raw) = split(id)?;
                (a, Some(raw))
            }
            None => (e.account.clone(), None),
        };
        anyhow::ensure!(!account.is_empty(), "which account?");
        let folder = match &e.folder {
            None => None,
            Some(f) if f.is_empty() => Some(String::new()),
            Some(f) => {
                let (a, raw) = split(f)?;
                anyhow::ensure!(a == account, "the folder is another account's");
                Some(raw)
            }
        };
        let change = ItemChange::from_edit(e, id, folder);
        if change.id.is_none() {
            change.check_new()?;
        }
        let raw = self
            .write_item(&account, ItemWrite::Save(Box::new(change)))
            .await?;
        Ok(format!("{account}:{raw}"))
    }

    async fn write_item(&self, account: &str, w: ItemWrite) -> anyhow::Result<String> {
        if self.private() {
            anyhow::bail!("not while the screen is shared");
        }
        self.touch();
        super::write::write(self, account, move |s, rec, cache| s.write(rec, cache, &w)).await
    }
}
