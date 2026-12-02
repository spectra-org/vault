//! The password generator (PD1's popover): words from the
//! EFF long list (bitwarden-crypto ships it), characters, or a PIN, from
//! the OS's random source. Returns the password and its strength in bits
//! (from how it was made, not from the text).

use bitwarden_crypto::EFF_LONG_WORD_LIST;
use spectra_vault_core::library::{GenKind, GenOptions};

use crate::secret::Secret;

const LOWER: &str = "abcdefghijkmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS: &str = "23456789";
const SYMBOLS: &str = "!@#$%^&*-_=+?";

/// A uniform number below `n` (rejection sampling, no modulo bias).
fn below(n: usize) -> anyhow::Result<usize> {
    assert!(n > 0 && n <= u32::MAX as usize);
    let n = n as u32;
    let zone = u32::MAX - (u32::MAX % n);
    loop {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("random: {e}"))?;
        let v = u32::from_le_bytes(b);
        if v < zone {
            return Ok((v % n) as usize);
        }
    }
}

fn pick(s: &str) -> anyhow::Result<char> {
    let c: Vec<char> = s.chars().collect();
    Ok(c[below(c.len())?])
}

/// The settings clamped to their ranges.
pub fn clamp(o: &GenOptions) -> GenOptions {
    let mut o = o.clone();
    o.length = match o.kind {
        GenKind::Words => o.length.clamp(3, 20),
        GenKind::Characters => o.length.clamp(8, 128),
        GenKind::Pin => o.length.clamp(4, 32),
    };
    o.separator = o.separator.chars().take(1).collect();
    o
}

pub fn generate(o: &GenOptions) -> anyhow::Result<(Secret, u32)> {
    let o = clamp(o);
    let n = o.length as usize;
    let (text, bits) = match o.kind {
        GenKind::Pin => {
            let s: String = (0..n)
                .map(|_| below(10).map(|d| char::from(b'0' + d as u8)))
                .collect::<anyhow::Result<_>>()?;
            (s, (n as f64 * 10f64.log2()) as u32)
        }
        GenKind::Words => {
            let mut words: Vec<String> = (0..n)
                .map(|_| below(EFF_LONG_WORD_LIST.len()).map(|i| EFF_LONG_WORD_LIST[i].to_string()))
                .collect::<anyhow::Result<_>>()?;
            let mut bits = n as f64 * (EFF_LONG_WORD_LIST.len() as f64).log2();
            if o.capitalize {
                let i = below(n)?;
                let mut c = words[i].chars();
                if let Some(f) = c.next() {
                    words[i] = f.to_uppercase().chain(c).collect();
                }
                bits += (n as f64).log2();
            }
            if o.number {
                let i = below(n)?;
                let d = below(100)?;
                words[i] = format!("{}{d}", words[i]);
                bits += (n as f64).log2() + 100f64.log2();
            }
            (words.join(&o.separator), bits as u32)
        }
        GenKind::Characters => {
            let mut pool = format!("{LOWER}{UPPER}");
            let mut need: Vec<&str> = vec![LOWER, UPPER];
            if o.number {
                pool.push_str(DIGITS);
                need.push(DIGITS);
            }
            if o.symbols {
                pool.push_str(SYMBOLS);
                need.push(SYMBOLS);
            }
            let mut c: Vec<char> = (0..n).map(|_| pick(&pool)).collect::<anyhow::Result<_>>()?;
            // One of each class asked for, at random places.
            for (k, set) in need.iter().enumerate() {
                if !c.iter().any(|x| set.contains(*x)) {
                    let at = below(n)?;
                    c[(at + k) % n] = pick(set)?;
                }
            }
            let bits = n as f64 * (pool.chars().count() as f64).log2();
            (c.into_iter().collect(), bits as u32)
        }
    };
    Ok((Secret::text(text), bits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_ranges() {
        let w = GenOptions::default();
        let (s, bits) = generate(&w).unwrap();
        assert_eq!(s.expose().split('-').count(), 5, "{}", s.expose());
        assert!(s.expose().chars().any(|c| c.is_ascii_uppercase()));
        assert!(s.expose().chars().any(|c| c.is_ascii_digit()));
        assert!(bits >= 64, "{bits}");
        let c = GenOptions {
            kind: GenKind::Characters,
            length: 20,
            ..Default::default()
        };
        let (s, _) = generate(&c).unwrap();
        assert_eq!(s.expose().chars().count(), 20);
        assert!(s.expose().chars().any(|c| SYMBOLS.contains(c)));
        let p = GenOptions {
            kind: GenKind::Pin,
            length: 1,
            ..Default::default()
        };
        let (s, _) = generate(&p).unwrap();
        assert_eq!(s.expose().len(), 4, "clamped to 4");
        assert!(s.expose().chars().all(|c| c.is_ascii_digit()));
        assert_ne!(
            generate(&w).unwrap().0.expose(),
            generate(&w).unwrap().0.expose()
        );
    }
}
