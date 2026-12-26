//! The lock that guards the recovery's pages at start, in the manner of
//! OrangeFox's alternative lockscreen: a PIN of four to eight digits, kept
//! as a salted hash in the settings rather than as it was typed.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// How many rounds the salted hash is stretched through before it is kept.
/// A PIN has few digits, so the stretching is what makes a hash read from
/// the settings slow to try guesses against.
const ROUNDS: usize = 4096;

/// The PIN a recovery's pages are held behind, as it is kept between
/// starts: the salt it was made with and the hash it comes to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    pub salt: String,
    pub hash: String,
}

impl Gate {
    /// The gate for `pin`, made afresh under `salt`.
    pub fn make(pin: &str, salt: String) -> Self {
        let hash = derive(&salt, pin);
        Self { salt, hash }
    }

    /// Whether `pin` is the one this gate was made with. The comparison
    /// takes as long whatever prefix matches, so a wrong PIN gives away
    /// nothing by timing.
    pub fn accepts(&self, pin: &str) -> bool {
        let came = derive(&self.salt, pin);
        let (a, b) = (came.as_bytes(), self.hash.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |same, (x, y)| same | (x ^ y)) == 0
    }
}

/// The salted hash of `pin` under `salt`, as lowercase hexadecimal.
pub fn derive(salt: &str, pin: &str) -> String {
    let mut digest = Sha256::digest(format!("skyward-gate:{salt}:{pin}").as_bytes());
    for _ in 1..ROUNDS {
        let mut hasher = Sha256::new();
        hasher.update(digest);
        digest = hasher.finalize();
    }
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// A fresh salt for a new PIN, from the clock and the address of a value
/// on the stack: enough to keep two phones' hashes apart without a
/// random-number device the recovery may not have.
pub fn new_salt() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let here = &now as *const u128 as usize;
    let mut seed = Sha256::new();
    seed.update(now.to_le_bytes());
    seed.update((here as u64).to_le_bytes());
    seed.update(std::process::id().to_le_bytes());
    let digest = seed.finalize();
    let mut out = String::with_capacity(32);
    for byte in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_accepts_only_its_own_pin() {
        let gate = Gate::make("2580", "salt".into());
        assert!(gate.accepts("2580"));
        assert!(!gate.accepts("2581"));
        assert!(!gate.accepts("25800"));
        assert!(!gate.accepts(""));
        assert_ne!(gate.hash, "2580", "the PIN is not kept as typed");
    }

    #[test]
    fn one_pin_under_two_salts_gives_two_hashes() {
        assert_ne!(Gate::make("2580", "a".into()).hash, Gate::make("2580", "b".into()).hash);
        assert_eq!(Gate::make("2580", "a".into()).hash, Gate::make("2580", "a".into()).hash);
    }

    #[test]
    fn a_salt_is_not_empty_and_differs_between_makes() {
        assert!(!new_salt().is_empty());
        assert_ne!(new_salt(), new_salt());
    }
}
