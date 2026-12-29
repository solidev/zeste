//! The application's list of formats: Django's `PASSWORD_HASHERS`.

use std::sync::Arc;

use super::{Argon2, Hasher, PasswordFormat, Pbkdf2};

/// The formats an application reads, the first of which hashes its new
/// passwords. By default PBKDF2 writes, and pbkdf2 and argon2 are read.
#[derive(Clone)]
pub struct Hashers {
    /// The one that hashes new passwords, asked first.
    writer: Arc<dyn Hasher>,
    /// The others read, in order: pbkdf2 and argon2 always, then the
    /// application's.
    readers: Vec<Arc<dyn PasswordFormat>>,
}

impl Default for Hashers {
    /// PBKDF2 with Django's iterations writes.
    fn default() -> Hashers {
        Hashers::writing(Pbkdf2::default())
    }
}

impl std::fmt::Debug for Hashers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hashers({} formats)", self.readers.len() + 1)
    }
}

impl Hashers {
    /// `writer` hashes new passwords; pbkdf2 and argon2 are read too.
    pub fn writing(writer: impl Hasher) -> Hashers {
        Hashers {
            writer: Arc::new(writer),
            readers: vec![Arc::new(Pbkdf2::default()), Arc::new(Argon2::default())],
        }
    }

    /// Another `writer`, the formats read kept.
    pub fn with_writer(mut self, writer: impl Hasher) -> Hashers {
        self.writer = Arc::new(writer);
        self
    }

    /// One more format read (a WordPress import's, say): hashes in it are
    /// checked, and made again in the writer's at the next sign-in unless
    /// the format says it is kept.
    pub fn also_read(mut self, format: impl PasswordFormat) -> Hashers {
        self.readers.push(Arc::new(format));
        self
    }

    /// The hash of a new password, by the writer.
    pub fn hash(&self, password: &str) -> Result<String, String> {
        self.writer.hash(password)
    }

    /// The format of `stored`: the writer's if it recognises it, else the
    /// first reader's that does.
    fn format_of(&self, stored: &str) -> Option<&dyn PasswordFormat> {
        if self.writer.recognises(stored) {
            return Some(&*self.writer as &dyn PasswordFormat);
        }
        self.readers
            .iter()
            .find(|r| r.recognises(stored))
            .map(|r| &**r)
    }

    /// Is `password` the one `stored` was made from? `false` for a format
    /// no hasher recognises.
    pub fn verify(&self, password: &str, stored: &str) -> bool {
        self.format_of(stored)
            .is_some_and(|f| f.verify(password, stored))
    }

    /// Is `stored` to be made again at the next sign-in? In the writer's
    /// format: when weaker than what it makes now. In another: unless that
    /// format is kept (argon2 when pbkdf2 writes). Unknown: never.
    pub fn outdated(&self, stored: &str) -> bool {
        if self.writer.recognises(stored) {
            return self.writer.outdated(stored);
        }
        self.format_of(stored)
            .is_some_and(|f| !f.kept_when_another_writes())
    }

    /// Takes the time a check takes, for an account that does not exist: a
    /// refusal is not faster than a wrong password.
    pub fn dummy(&self) {
        let _ = self.writer.hash("zeste");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_format_read_the_writers_made() {
        let pbkdf2 = Hashers::writing(Pbkdf2::test());
        let argon2 = Hashers::writing(Argon2::test());
        let (p, a) = (pbkdf2.hash("x").unwrap(), argon2.hash("x").unwrap());
        for h in [&pbkdf2, &argon2] {
            assert!(h.verify("x", &p) && h.verify("x", &a));
            assert!(!h.verify("y", &p) && !h.verify("y", &a));
            assert!(!h.verify("x", "md5$s$h") && !h.outdated("md5$s$h"));
        }
        // pbkdf2 writes: argon2 kept; argon2 writes: pbkdf2 made again.
        assert!(!pbkdf2.outdated(&a) && argon2.outdated(&p));
        assert!(!pbkdf2.outdated(&p) && !argon2.outdated(&a));
        let more = pbkdf2.with_writer(Pbkdf2 { iterations: 2000 });
        assert!(more.outdated(&p));
    }

    /// A format of the application's, read only: `plain$<password>`.
    struct Plain;

    impl PasswordFormat for Plain {
        fn recognises(&self, stored: &str) -> bool {
            stored.starts_with("plain$")
        }
        fn verify(&self, password: &str, stored: &str) -> bool {
            stored == format!("plain${password}")
        }
        fn outdated(&self, _: &str) -> bool {
            false
        }
    }

    #[test]
    fn a_format_of_the_applications() {
        let h = Hashers::default().also_read(Plain);
        assert!(h.verify("x", "plain$x") && !h.verify("y", "plain$x"));
        assert!(h.outdated("plain$x"));
    }
}
