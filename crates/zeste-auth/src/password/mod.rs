//! Passwords: the formats of a stored hash zeste reads, and the one it
//! writes.
//!
//! As Django's `PASSWORD_HASHERS`, an application has a list of formats
//! ([`Hashers`]): the first one hashes every new password, all of them are
//! read. Two come with zeste-auth:
//!
//! - [`Pbkdf2`], Django's `pbkdf2_sha256$<iterations>$<salt>$<hash>`, the
//!   one written by default: a password set by zeste is one Django reads,
//!   and the other way round;
//! - [`Argon2`], argon2id, written as a PHC string
//!   (`$argon2id$v=19$m=…,t=…,p=…$<salt>$<hash>`), also read in Django's
//!   shape (`argon2$argon2id$…`).
//!
//! Another system's format (WordPress's, an old shop's) is a
//! [`PasswordFormat`] the application writes and adds with
//! `Auth::also_read`; one zeste may also write is a [`Hasher`].

mod argon2;
mod hashers;
mod pbkdf2;

pub use argon2::Argon2;
pub use hashers::Hashers;
pub use pbkdf2::{ITERATIONS, Pbkdf2};

/// A format of stored password hash that zeste can check: Django's
/// `BasePasswordHasher`, for reading.
pub trait PasswordFormat: Send + Sync + 'static {
    /// Is `stored` in this format (its prefix, usually)?
    fn recognises(&self, stored: &str) -> bool;

    /// Is `password` the one `stored` (in this format) was made from? In
    /// constant time; `false` for a malformed hash, never a panic.
    fn verify(&self, password: &str, stored: &str) -> bool;

    /// Is `stored` (in this format) weaker than what this format's
    /// settings make now? Asked of the format that writes: such a hash is
    /// made again at the next sign-in.
    fn outdated(&self, stored: &str) -> bool;

    /// Is a hash of this format kept when another one writes? `false` by
    /// default: an old format (pbkdf2, a WordPress hash) is made again in
    /// the writing format at the next sign-in. `true` for a strong one
    /// (argon2), which is never downgraded.
    fn kept_when_another_writes(&self) -> bool {
        false
    }
}

/// A format zeste also writes: the hash of a new password.
pub trait Hasher: PasswordFormat {
    /// The hash of `password`, with a new random salt; an error when it
    /// cannot be made (no randomness from the system, say).
    fn hash(&self, password: &str) -> Result<String, String>;
}

/// Can this account sign in with a password at all (Django's
/// `has_usable_password`)?
pub fn usable(stored: &str) -> bool {
    !stored.is_empty() && !stored.starts_with('!')
}

/// Are `a` and `b` equal? In a time that does not depend on where they
/// differ: a code compared does not tell its first wrong byte.
pub(crate) fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
