//! One ssh-agent connection (105): lists the open vaults' SSH keys and
//! signs with them once the gate allows it. Ports: `KeySource` (the keys),
//! `Gate` (the confirm prompt in the shell). Only list, sign and the
//! session-bind extension are spoken; everything else (adding keys,
//! locking the agent) is refused.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use spectra_rt::io::{AsyncReadExt, AsyncWriteExt};

use super::keys::blob_fingerprint;
use super::wire::{self, Reader, Writer};

pub struct KeyInfo {
    /// `<account>:<item id>`.
    pub id: String,
    pub name: String,
    pub account: String,
    pub blob: Vec<u8>,
    pub fingerprint: String,
}

pub trait KeySource: Send + Sync {
    fn keys(&self) -> Vec<KeyInfo>;
    fn sign(&self, id: &str, data: &[u8], flags: u32) -> Option<Vec<u8>>;
}

/// What the confirm prompt shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub key_id: String,
    pub key: String,
    pub account: String,
    pub fingerprint: String,
    pub program: String,
    pub host_key: String,
}

pub type Answer = Pin<Box<dyn Future<Output = bool> + Send>>;

pub trait Gate: Send + Sync {
    fn ask(&self, a: Ask) -> Answer;
}

/// Answers one request; `host_key` is what session-bind told us.
pub async fn answer(
    msg: &[u8],
    program: &str,
    host_key: &mut String,
    keys: &dyn KeySource,
    gate: &dyn Gate,
) -> Vec<u8> {
    let mut r = Reader(msg);
    match r.u8() {
        Some(wire::REQUEST_IDENTITIES) => {
            let ks = keys.keys();
            let mut w = Writer::default();
            w.u8(wire::IDENTITIES_ANSWER).u32(ks.len() as u32);
            for k in &ks {
                w.string(&k.blob).string(k.name.as_bytes());
            }
            w.frame()
        }
        Some(wire::SIGN_REQUEST) => {
            let (Some(blob), Some(data)) = (r.string(), r.string()) else {
                return wire::simple(wire::FAILURE);
            };
            let flags = r.u32().unwrap_or(0);
            let Some(k) = keys.keys().into_iter().find(|k| k.blob == blob) else {
                return wire::simple(wire::FAILURE);
            };
            let ask = Ask {
                key_id: k.id.clone(),
                key: k.name,
                account: k.account,
                fingerprint: k.fingerprint,
                program: program.to_string(),
                host_key: host_key.clone(),
            };
            if !gate.ask(ask).await {
                return wire::simple(wire::FAILURE);
            }
            match keys.sign(&k.id, data, flags) {
                Some(sig) => Writer::default()
                    .u8(wire::SIGN_RESPONSE)
                    .string(&sig)
                    .frame(),
                None => wire::simple(wire::FAILURE),
            }
        }
        Some(wire::EXTENSION) => match r.string() {
            Some(b"session-bind@openssh.com") => match r.string() {
                Some(hk) => {
                    *host_key = blob_fingerprint(hk);
                    wire::simple(wire::SUCCESS)
                }
                None => wire::simple(wire::FAILURE),
            },
            _ => wire::simple(wire::FAILURE),
        },
        _ => wire::simple(wire::FAILURE),
    }
}

/// Serves one client until it hangs up.
pub async fn serve<S>(mut s: S, program: String, keys: Arc<dyn KeySource>, gate: Arc<dyn Gate>)
where
    S: spectra_rt::io::AsyncRead + spectra_rt::io::AsyncWrite + Unpin,
{
    let mut host_key = String::new();
    loop {
        let mut len = [0u8; 4];
        if s.read_exact(&mut len).await.is_err() {
            return;
        }
        let n = u32::from_be_bytes(len) as usize;
        if n == 0 || n > wire::MAX {
            return;
        }
        let mut msg = vec![0u8; n];
        if s.read_exact(&mut msg).await.is_err() {
            return;
        }
        let out = answer(&msg, &program, &mut host_key, keys.as_ref(), gate.as_ref()).await;
        if s.write_all(&out).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;
    use crate::ssh::keys::Key;
    use std::sync::Mutex;

    struct One(Key);
    impl KeySource for One {
        fn keys(&self) -> Vec<KeyInfo> {
            vec![KeyInfo {
                id: "p:1".into(),
                name: "git key".into(),
                account: "p".into(),
                blob: self.0.blob(),
                fingerprint: self.0.fingerprint(),
            }]
        }
        fn sign(&self, _id: &str, data: &[u8], flags: u32) -> Option<Vec<u8>> {
            self.0.sign(data, flags)
        }
    }

    struct Say(bool, Mutex<Vec<Ask>>);
    impl Gate for Say {
        fn ask(&self, a: Ask) -> Answer {
            self.1.lock().unwrap().push(a);
            let v = self.0;
            Box::pin(async move { v })
        }
    }

    fn key() -> One {
        One(Key::parse(&Secret::text(
            include_str!("../bitwarden/testdata/ed25519").into(),
        ))
        .unwrap())
    }

    #[spectra_rt::test]
    async fn lists_signs_and_refuses() {
        let k = key();
        let yes = Say(true, Mutex::default());
        let mut hk = String::new();
        let list = answer(&[wire::REQUEST_IDENTITIES], "ssh", &mut hk, &k, &yes).await;
        let mut r = Reader(&list[4..]);
        assert_eq!(r.u8(), Some(wire::IDENTITIES_ANSWER));
        assert_eq!(r.u32(), Some(1));
        let blob = r.string().unwrap().to_vec();
        assert_eq!(r.string(), Some(&b"git key"[..]));

        let mut bind = Writer::default();
        bind.u8(wire::EXTENSION)
            .string(b"session-bind@openssh.com")
            .string(&blob);
        let out = answer(&bind.0, "ssh", &mut hk, &k, &yes).await;
        assert_eq!(out[4], wire::SUCCESS);
        assert!(hk.starts_with("SHA256:"));

        let mut req = Writer::default();
        req.u8(wire::SIGN_REQUEST)
            .string(&blob)
            .string(b"data")
            .u32(0);
        let out = answer(&req.0, "git", &mut hk, &k, &yes).await;
        assert_eq!(out[4], wire::SIGN_RESPONSE);
        let asked = yes.1.lock().unwrap().clone();
        assert_eq!(
            (asked[0].program.as_str(), asked[0].key.as_str()),
            ("git", "git key")
        );
        assert_eq!(asked[0].host_key, hk);

        let no = Say(false, Mutex::default());
        assert_eq!(
            answer(&req.0, "git", &mut hk, &k, &no).await[4],
            wire::FAILURE
        );
        let mut other = Writer::default();
        other
            .u8(wire::SIGN_REQUEST)
            .string(b"unknown")
            .string(b"d")
            .u32(0);
        assert_eq!(
            answer(&other.0, "git", &mut hk, &k, &yes).await[4],
            wire::FAILURE
        );
        assert_eq!(
            answer(&[17], "x", &mut hk, &k, &yes).await[4],
            wire::FAILURE,
            "add identity refused"
        );
    }
}
