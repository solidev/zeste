//! argon2, written as a PHC string (`$argon2id$v=19$m=…,t=…,p=…$salt$hash`,
//! what the argon2 crate and most tools outside Django write), read in that
//! shape and in Django's (`argon2$argon2id$…`, the same string behind
//! Django's name of the algorithm).

use ::argon2::password_hash::phc::PasswordHash;
use ::argon2::password_hash::{PasswordHasher, PasswordVerifier};
use ::argon2::{Algorithm, Params, Version};

use super::{Hasher, PasswordFormat};

/// Django's prefix before the PHC string.
const DJANGO: &str = "argon2";

/// argon2id with these costs for a new hash (a stored one says its own,
/// and may be argon2i or argon2d: old Django wrote argon2i).
#[derive(Debug, Clone)]
pub struct Argon2 {
    params: Params,
}

impl Default for Argon2 {
    /// The argon2 crate's costs, OWASP's minimum: 19 MiB, 2 passes, 1 lane
    /// (about 20 ms).
    fn default() -> Argon2 {
        Argon2 {
            params: Params::DEFAULT,
        }
    }
}

impl Argon2 {
    /// argon2id with `memory` KiB, `time` passes, `parallelism` lanes;
    /// an error for costs argon2 refuses (less than 8 KiB a lane, no
    /// pass, no lane).
    pub fn new(memory: u32, time: u32, parallelism: u32) -> Result<Argon2, String> {
        let params = Params::new(memory, time, parallelism, None)
            .map_err(|e| format!("argon2 costs m={memory}, t={time}, p={parallelism}: {e}"))?;
        Ok(Argon2 { params })
    }

    /// The least costs (8 KiB, 1 pass, 1 lane): a test's users, hashed
    /// in no time.
    pub fn test() -> Argon2 {
        const LEAST: Params = match Params::new(8, 1, 1, None) {
            Ok(params) => params,
            // Not met: 8 KiB, 1 pass, 1 lane are argon2's least costs.
            Err(_) => Params::DEFAULT,
        };
        Argon2 { params: LEAST }
    }

    /// The memory (KiB), passes and lanes of a new hash.
    pub fn costs(&self) -> (u32, u32, u32) {
        let p = &self.params;
        (p.m_cost(), p.t_cost(), p.p_cost())
    }
}

/// The PHC string of a stored hash, in either shape; `None` for another
/// format or a malformed one.
fn parse(stored: &str) -> Option<PasswordHash> {
    let phc = stored
        .strip_prefix(DJANGO)
        .filter(|rest| rest.starts_with("$argon2"))
        .unwrap_or(stored);
    if !phc.starts_with("$argon2") {
        return None;
    }
    PasswordHash::new(phc).ok()
}

impl PasswordFormat for Argon2 {
    fn recognises(&self, stored: &str) -> bool {
        stored.starts_with("$argon2") || stored.starts_with("argon2$argon2")
    }

    /// The hash's own variant, version and costs; the crate compares in
    /// constant time.
    fn verify(&self, password: &str, stored: &str) -> bool {
        parse(stored).is_some_and(|hash| {
            ::argon2::Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        })
    }

    /// Not argon2id, or less memory or fewer passes than now; a hash made
    /// stronger elsewhere is kept.
    fn outdated(&self, stored: &str) -> bool {
        let Some(hash) = parse(stored) else {
            return false;
        };
        let Ok(params) = Params::try_from(&hash) else {
            return false;
        };
        hash.algorithm.as_str() != Algorithm::Argon2id.as_str()
            || params.m_cost() < self.params.m_cost()
            || params.t_cost() < self.params.t_cost()
    }

    fn kept_when_another_writes(&self) -> bool {
        true
    }
}

impl Hasher for Argon2 {
    /// A PHC string, `$argon2id$v=19$…`, with a random 16-byte salt.
    fn hash(&self, password: &str) -> Result<String, String> {
        let hasher =
            ::argon2::Argon2::new(Algorithm::Argon2id, Version::V0x13, self.params.clone());
        hasher
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(|error| format!("argon2: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made once with argon2-cffi 25 (Django's library), salt
    // "abcdefghijklmnop", password "zeste-secret".
    /// The argon2 crate's own: its costs, bare PHC.
    const PHC: &str = "$argon2id$v=19$m=19456,t=2,p=1$YWJjZGVmZ2hpamtsbW5vcA$O/12C4DXlkhetlu84Lii6z4X3qOOXN+k+3X6mYdNUSY";
    /// Django 6's `Argon2PasswordHasher`: its prefix, its costs.
    const DJANGO_6: &str = "argon2$argon2id$v=19$m=102400,t=2,p=8$YWJjZGVmZ2hpamtsbW5vcA$Tfoye4BvN0DqZ+o14KocEGMwGJSR7Zv/8+0G8WWERg8";
    /// Old Django's argon2i.
    const ARGON2I: &str =
        "$argon2i$v=19$m=512,t=2,p=2$YWJjZGVmZ2hpamtsbW5vcA$W+fqXrKEZYzdHWERw/030w";

    #[test]
    fn hashes_made_elsewhere() {
        let a = Argon2::default();
        for stored in [PHC, DJANGO_6, ARGON2I] {
            assert!(a.recognises(stored), "{stored}");
            assert!(a.verify("zeste-secret", stored), "{stored}");
            assert!(!a.verify("zeste-Secret", stored), "{stored}");
        }
    }

    #[test]
    fn outdated_only_when_weaker() {
        let a = Argon2::default();
        assert!(!a.outdated(PHC) && !a.outdated(DJANGO_6) && a.outdated(ARGON2I));
        let more = Argon2::new(65536, 3, 1).unwrap();
        assert!(more.outdated(PHC) && more.outdated(DJANGO_6));
        assert!(!Argon2::test().outdated(PHC));
    }

    #[test]
    fn made_here() {
        let a = Argon2::test();
        let made = a.hash("x").unwrap();
        assert!(made.starts_with("$argon2id$v=19$m=8,t=1,p=1$"));
        assert!(a.verify("x", &made) && !a.verify("y", &made));
        assert!(Argon2::new(1, 1, 1).is_err());
    }

    #[test]
    fn malformed() {
        let a = Argon2::default();
        for stored in [
            "",
            "argon2$",
            "$argon2id$garbage",
            "argon2$argon2id$v=19$m=x",
        ] {
            assert!(!a.verify("x", stored) && !a.outdated(stored), "{stored}");
        }
        assert!(!a.recognises("pbkdf2_sha256$1000$s$h") && !a.recognises("argon2$x"));
    }
}
