//! Django's format: `pbkdf2_sha256$<iterations>$<salt>$<hash>`.

use base64::Engine;
use rand::Rng;
use sha2::Sha256;

use super::{Hasher, PasswordFormat, constant_eq};

/// Django 6's count.
pub const ITERATIONS: u32 = 1_200_000;

/// Django's name of the algorithm, the hash's first part.
const ALGORITHM: &str = "pbkdf2_sha256";

/// PBKDF2-HMAC-SHA256 in Django's format, with `iterations` for a new
/// hash (a stored one says its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pbkdf2 {
    /// The iterations of a new hash; a stored one with fewer is outdated.
    pub iterations: u32,
}

impl Default for Pbkdf2 {
    /// Django 6's 1,200,000 iterations.
    fn default() -> Pbkdf2 {
        Pbkdf2 {
            iterations: ITERATIONS,
        }
    }
}

impl Pbkdf2 {
    /// A few iterations (1,000): a test's users, hashed in no time.
    pub fn test() -> Pbkdf2 {
        Pbkdf2 { iterations: 1000 }
    }
}

/// What a stored hash says of itself.
struct Stored<'a> {
    iterations: u32,
    salt: &'a str,
    hash: &'a str,
}

/// Reads a stored hash; `None` for another format or a malformed one.
fn parse(stored: &str) -> Option<Stored<'_>> {
    let mut parts = stored.splitn(4, '$');
    let (algorithm, iterations, salt, hash) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if algorithm != ALGORITHM {
        return None;
    }
    Some(Stored {
        iterations: iterations.parse().ok()?,
        salt,
        hash,
    })
}

/// PBKDF2-HMAC-SHA256 of `password`, in base64: Django's hash's last part.
fn derive(password: &str, salt: &str, iterations: u32) -> String {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt.as_bytes(), iterations, &mut out);
    base64::engine::general_purpose::STANDARD.encode(out)
}

/// A random salt, as Django makes one: 22 letters and digits.
fn salt() -> String {
    rand::rng()
        .sample_iter(&rand::distr::Alphanumeric)
        .take(22)
        .map(char::from)
        .collect()
}

impl PasswordFormat for Pbkdf2 {
    fn recognises(&self, stored: &str) -> bool {
        stored.starts_with("pbkdf2_sha256$")
    }

    fn verify(&self, password: &str, stored: &str) -> bool {
        let Some(stored) = parse(stored) else {
            return false;
        };
        let derived = derive(password, stored.salt, stored.iterations);
        constant_eq(derived.as_bytes(), stored.hash.as_bytes())
    }

    /// Fewer iterations than now.
    fn outdated(&self, stored: &str) -> bool {
        parse(stored).is_some_and(|s| s.iterations < self.iterations)
    }
}

impl Hasher for Pbkdf2 {
    fn hash(&self, password: &str) -> Result<String, String> {
        let salt = salt();
        let iterations = self.iterations;
        Ok(format!(
            "{ALGORITHM}${iterations}${salt}${}",
            derive(password, &salt, iterations)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn djangos_hashes() {
        // Django 6.0.6's PBKDF2PasswordHasher().encode("zeste-secret",
        // "abcdefghijklmnopqrstuv", 1000).
        let stored = "pbkdf2_sha256$1000$abcdefghijklmnopqrstuv$Dhq3pHpAob4KLrobNjmxG8ll1HX74UyxbixYScdDoS8=";
        let p = Pbkdf2::test();
        assert!(p.recognises(stored) && p.verify("zeste-secret", stored));
        assert!(!p.verify("zeste-Secret", stored));
        let made = p.hash("x").unwrap();
        let more = Pbkdf2 { iterations: 2000 };
        assert!(p.verify("x", &made) && more.outdated(&made) && !p.outdated(&made));
        assert_eq!(parse(&made).unwrap().salt.len(), 22);
        assert!(!p.verify("x", "argon2$…") && !p.recognises("$argon2id$…"));
        assert!(!p.verify("x", "pbkdf2_sha256$notanumber$s$aGk="));
        assert!(!p.verify("x", "pbkdf2_sha256$1000$s"));
    }
}
