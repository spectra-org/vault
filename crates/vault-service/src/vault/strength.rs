//! Password strength (the Passwords app's Security): a
//! simple local estimate, no network and no word lists. Bits = length ×
//! log2(the pool the characters come from), with the repeats and runs
//! taken off; below `WEAK` bits a password counts as weak. Reused: the same
//! password on two items of the open accounts. Breached (Have I Been
//! Pwned) is later and opt-in.

/// Under this many bits a password is weak.
pub const WEAK: u32 = 50;

pub fn bits(pw: &str) -> u32 {
    let chars: Vec<char> = pw.chars().collect();
    if chars.is_empty() {
        return 0;
    }
    let mut pool = 0u32;
    if chars.iter().any(char::is_ascii_lowercase) {
        pool += 26;
    }
    if chars.iter().any(char::is_ascii_uppercase) {
        pool += 26;
    }
    if chars.iter().any(char::is_ascii_digit) {
        pool += 10;
    }
    if chars.iter().any(|c| c.is_ascii_punctuation() || *c == ' ') {
        pool += 33;
    }
    if chars.iter().any(|c| !c.is_ascii()) {
        pool += 100;
    }
    // Characters that repeat the one before, or continue a run (abc, 123),
    // count a quarter.
    let mut effective = 1.0f64;
    for w in chars.windows(2) {
        let (a, b) = (w[0] as i64, w[1] as i64);
        effective += if a == b || (b - a).abs() == 1 {
            0.25
        } else {
            1.0
        };
    }
    (effective * f64::from(pool.max(2)).log2()).floor() as u32
}

pub fn weak(pw: &str) -> bool {
    bits(pw) < WEAK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates() {
        assert!(weak("hunter2"));
        assert!(weak("password"));
        assert!(weak("aaaaaaaaaaaaaaaa"), "{}", bits("aaaaaaaaaaaaaaaa"));
        assert!(weak("1234567890123"));
        assert!(!weak("c7#Qm-vT2pX!r9Lw"));
        assert!(!weak("fjord-Ample-tulip-73-quench"));
        assert_eq!(bits(""), 0);
    }
}
