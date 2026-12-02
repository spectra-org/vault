//! TOTP codes (105), generated here (RFC 6238): a login's `totp` field is
//! an `otpauth://totp/…?secret=…` URI, a bare base32 seed, or Steam's
//! `steam://<seed>` (5 characters from Steam's alphabet).

use hmac::{Hmac, KeyInit, Mac};
use spectra_vault_core::model::Code;

use crate::secret::Secret;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algo {
    Sha1,
    Sha256,
    Sha512,
}

#[derive(Debug, PartialEq)]
pub struct Spec {
    pub key: Secret,
    pub algo: Algo,
    pub digits: u32,
    pub period: u32,
    pub steam: bool,
}

const STEAM: &[u8] = b"23456789BCDFGHJKMNPQRTVWXY";

fn base32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u64, 0u32);
    for c in s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
    {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u64 - 'A' as u64,
            c @ '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        k.eq_ignore_ascii_case(key).then(|| {
            percent_encoding::percent_decode_str(v)
                .decode_utf8_lossy()
                .into_owned()
        })
    })
}

/// Reads a `totp` field; `None` when it is none of the known forms.
pub fn parse(field: &str) -> Option<Spec> {
    let f = field.trim();
    if let Some(seed) = f.strip_prefix("steam://") {
        return Some(Spec {
            key: Secret::new(base32(seed)?),
            algo: Algo::Sha1,
            digits: 5,
            period: 30,
            steam: true,
        });
    }
    if let Some(rest) = f.strip_prefix("otpauth://") {
        let (kind, rest) = rest.split_once('/')?;
        if !kind.eq_ignore_ascii_case("totp") {
            return None;
        }
        let query = rest.split_once('?')?.1;
        let algo = match param(query, "algorithm")
            .as_deref()
            .map(str::to_ascii_uppercase)
        {
            None => Algo::Sha1,
            Some(a) if a == "SHA1" => Algo::Sha1,
            Some(a) if a == "SHA256" => Algo::Sha256,
            Some(a) if a == "SHA512" => Algo::Sha512,
            Some(_) => return None,
        };
        let digits = param(query, "digits").map_or(Some(6), |d| d.parse().ok())?;
        let period = param(query, "period").map_or(Some(30), |p| p.parse().ok())?;
        if !(1..=10).contains(&digits) || period == 0 {
            return None;
        }
        return Some(Spec {
            key: Secret::new(base32(&param(query, "secret")?)?),
            algo,
            digits,
            period,
            steam: false,
        });
    }
    Some(Spec {
        key: Secret::new(base32(f)?),
        algo: Algo::Sha1,
        digits: 6,
        period: 30,
        steam: false,
    })
}

fn hmac(algo: Algo, key: &[u8], msg: &[u8]) -> Vec<u8> {
    macro_rules! mac {
        ($h:ty) => {{
            let mut m = <Hmac<$h> as KeyInit>::new_from_slice(key).expect("any key length");
            m.update(msg);
            m.finalize().into_bytes().to_vec()
        }};
    }
    match algo {
        Algo::Sha1 => mac!(sha1::Sha1),
        Algo::Sha256 => mac!(sha2::Sha256),
        Algo::Sha512 => mac!(sha2::Sha512),
    }
}

/// The code at unix time `now`.
pub fn code(spec: &Spec, now: u64) -> Code {
    let period = spec.period as u64;
    let counter = now / period;
    let h = hmac(spec.algo, spec.key.bytes(), &counter.to_be_bytes());
    let o = (h[h.len() - 1] & 0x0f) as usize;
    let bin = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]);
    let code = if spec.steam {
        let mut v = bin;
        (0..spec.digits)
            .map(|_| {
                let c = STEAM[(v % STEAM.len() as u32) as usize] as char;
                v /= STEAM.len() as u32;
                c
            })
            .collect()
    } else {
        let m = 10u64.pow(spec.digits);
        format!("{:0w$}", bin as u64 % m, w = spec.digits as usize)
    };
    Code {
        code,
        period: spec.period,
        left: (period - now % period) as u32,
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 6238 appendix B, 8 digits.
    #[test]
    fn rfc6238_vectors() {
        let sha1 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let s = parse(&format!("otpauth://totp/x?secret={sha1}&digits=8")).unwrap();
        assert_eq!(code(&s, 59).code, "94287082");
        assert_eq!(code(&s, 1111111109).code, "07081804");
        assert_eq!(code(&s, 59).left, 1);
        let k256 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA";
        let s = parse(&format!(
            "otpauth://totp/x?secret={k256}&digits=8&algorithm=SHA256"
        ))
        .unwrap();
        assert_eq!(code(&s, 59).code, "46119246");
        let k512 = "GEZDGNBVGY3TQOJQ".repeat(6) + "GEZDGNA";
        let s = parse(&format!(
            "otpauth://totp/x?secret={k512}&digits=8&algorithm=SHA512"
        ))
        .unwrap();
        assert_eq!(code(&s, 59).code, "90693936");
    }

    #[test]
    fn forms() {
        let bare = parse("jbsw y3dp ehpk 3pxp").unwrap();
        assert_eq!((bare.digits, bare.period), (6, 30));
        assert_eq!(code(&bare, 0).code.len(), 6);
        let steam = parse("steam://JBSWY3DPEHPK3PXP").unwrap();
        let c = code(&steam, 1000).code;
        assert_eq!(c.len(), 5);
        assert!(c.bytes().all(|b| STEAM.contains(&b)), "{c}");
        assert!(parse("otpauth://hotp/x?secret=JBSW").is_none());
        assert!(parse("otpauth://totp/x?secret=JBSW&algorithm=MD5").is_none());
        assert!(parse("not base32!").is_none());
        assert!(parse("").is_none());
    }
}
