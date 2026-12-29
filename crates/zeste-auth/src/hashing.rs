//! How the plugin hashes passwords: the builder methods choosing the
//! hasher of new passwords and the formats read (`password::Hashers`),
//! and their variables, `ZESTE_AUTH_HASHER` and `ZESTE_AUTH_ITERATIONS`.

use super::password::{Argon2, Hasher, PasswordFormat, Pbkdf2};
use super::{Auth, AuthUser};

impl<U: AuthUser> Auth<U> {
    /// New passwords hashed with PBKDF2 and these iterations (the default,
    /// with Django 6's 1,200,000). A pbkdf2 hash with fewer is hashed again
    /// at its next sign-in.
    pub fn iterations(self, iterations: u32) -> Auth<U> {
        self.hasher(Pbkdf2 { iterations })
    }

    /// New passwords hashed with argon2id, at the argon2 crate's costs
    /// (19 MiB, 2 passes, 1 lane), as a PHC string (`$argon2id$v=19$…`).
    /// A pbkdf2 hash is made argon2 at its next sign-in.
    pub fn argon2(self) -> Auth<U> {
        self.hasher(Argon2::default())
    }

    /// New passwords hashed by `hasher` (`Argon2::new(65536, 3, 1)?`, an
    /// application's own). pbkdf2 and argon2 hashes are still read; one
    /// in another format than the writer's is made again at its next
    /// sign-in, unless it is argon2 (never downgraded).
    pub fn hasher(mut self, hasher: impl Hasher) -> Auth<U> {
        self.config.hashers = self.config.hashers.with_writer(hasher);
        self
    }

    /// One more format of stored password read: an imported system's (a
    /// WordPress's, say), which the application writes as a
    /// [`PasswordFormat`]. Its hashes are made again in the writer's format
    /// at their next sign-in, unless the format says they are kept.
    pub fn also_read(mut self, format: impl PasswordFormat) -> Auth<U> {
        self.config.hashers = self.config.hashers.also_read(format);
        self
    }

    /// The hasher the environment says: `ZESTE_AUTH_HASHER` (`pbkdf2`, the
    /// default, or `argon2`), and `ZESTE_AUTH_ITERATIONS` (PBKDF2's, fewer
    /// for the tests). Another word, or iterations with argon2, is an
    /// error.
    pub fn hasher_from_env(self) -> Result<Auth<U>, String> {
        let iterations = zeste::db::settings::parsed::<u32>("ZESTE_AUTH_ITERATIONS", "a number")?;
        let hasher = zeste::db::settings::text("ZESTE_AUTH_HASHER");
        Ok(match (hasher.as_deref(), iterations) {
            (None | Some("pbkdf2"), Some(iterations)) => self.iterations(iterations),
            (None | Some("pbkdf2"), None) => self,
            (Some("argon2"), None) => self.argon2(),
            (Some("argon2"), Some(_)) => {
                return Err(
                    "ZESTE_AUTH_ITERATIONS is PBKDF2's: unset it with ZESTE_AUTH_HASHER=argon2"
                        .to_owned(),
                );
            }
            (Some(other), _) => {
                return Err(format!(
                    "ZESTE_AUTH_HASHER={other}: not a hasher (pbkdf2 or argon2)"
                ));
            }
        })
    }
}
