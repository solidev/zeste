//! Signed links ([`Storage::signed_url`]): an address to one stored file,
//! private or not, that works without credentials until it expires. The
//! application checks the rights when it makes the link (a buyer's ebook,
//! a user's own document); the link then needs none: a browser opens it,
//! a mail carries it. As a presigned S3 address, for any storage.
//!
//! The link is `<path>/<key>?name=…&exp=…&sig=…`: `sig` the HMAC-SHA256 of
//! the key, the file's name, the attachment flag and the expiry, by the
//! storage's signing key (`ZESTE_STORAGE_SIGNING_KEY`, or
//! [`Storage::signing_key`]). Changing any part breaks it; the key cannot
//! be guessed from another link.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use super::Storage;
use zeste::api::{Answer, ApiError, Request};

/// Where the signed links are served, unless said
/// ([`Storage::signed_path`]).
pub(super) const SIGNED_PATH: &str = "/download";

/// What is signed: the key, the name, the attachment flag, the expiry.
fn message(key: &str, name: &str, attachment: bool, expires: u64) -> String {
    format!("{key}\n{name}\n{}\n{expires}", u8::from(attachment))
}

fn mac(secret: &[u8]) -> Hmac<Sha256> {
    #[allow(clippy::expect_used, reason = "HMAC takes a key of any length")]
    Hmac::<Sha256>::new_from_slice(secret).expect("any key")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    text.len()
        .is_multiple_of(2)
        .then(|| {
            (0..text.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
                .collect()
        })
        .flatten()
}

/// A query's value: what is not a letter, a digit or `-._~`
/// percent-encoded.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Storage {
    /// The key signed links are signed with (at least 32 bytes of
    /// secret): without it, [`Storage::signed_url`] refuses.
    pub fn signing_key(self, secret: &str) -> Storage {
        let secret = secret.as_bytes().to_vec();
        self.change(|inner| inner.signing = Some(secret))
    }

    /// Where the signed links are served (`/download` by default).
    pub fn signed_path(self, path: &str) -> Storage {
        let path = format!("/{}", path.trim_matches('/'));
        self.change(|inner| inner.signed_path = path)
    }

    /// A link to the file `key` that works for `ttl`, without credentials:
    /// `/download/<key>?name=…&exp=…&sig=…`, sent as `filename`
    /// (`attachment`: saved, not shown). Check who may have the file
    /// before making it. `Err` without a signing key.
    pub fn signed_url(
        &self,
        key: &str,
        filename: &str,
        attachment: bool,
        ttl: Duration,
    ) -> Result<String, ApiError> {
        let Some(secret) = &self.inner.signing else {
            return Err(ApiError::Internal(
                "signed links need the storage's signing key (ZESTE_STORAGE_SIGNING_KEY)"
                    .to_owned(),
            ));
        };
        let expires = now() + ttl.as_secs();
        let mut mac = mac(secret);
        mac.update(message(key, filename, attachment, expires).as_bytes());
        let sig = hex(&mac.finalize().into_bytes());
        let name = encoded(filename);
        let inline = if attachment { "" } else { "&inline=1" };
        Ok(format!(
            "{}/{key}?name={name}&exp={expires}&sig={sig}{inline}",
            self.inner.signed_path
        ))
    }

    /// The answer of a signed link: the file when its signature holds and
    /// it has not expired ([`Storage::download_for`]: ranges, `ETag`),
    /// else a 404 (an expired link says nothing more than a wrong one).
    pub(super) async fn signed(
        &self,
        request: &Request,
        key: Option<String>,
    ) -> Result<Answer, ApiError> {
        let (key, name, attachment) = self
            .checked(request, key.as_deref())
            .ok_or(ApiError::NotFound)?;
        self.found(request, key, &name, attachment).await
    }

    /// The key, the name and the attachment flag of a link whose
    /// signature holds and that has not expired.
    fn checked<'k>(
        &self,
        request: &Request,
        key: Option<&'k str>,
    ) -> Option<(&'k str, String, bool)> {
        let (secret, key) = (self.inner.signing.as_ref()?, key?);
        let params = zeste::api::QueryParams::parse(&request.query);
        use zeste::api::params::RawParams as _;
        let name = params.get("name")?.to_owned();
        let expires: u64 = params.get("exp")?.parse().ok()?;
        let sig = unhex(params.get("sig")?)?;
        let attachment = params.get("inline").is_none();
        if expires < now() {
            return None;
        }
        let mut mac = mac(secret);
        mac.update(message(key, &name, attachment, expires).as_bytes());
        mac.verify_slice(&sig).ok()?;
        Some((key, name, attachment))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An expired link is refused, though its signature holds.
    #[test]
    fn an_expired_link() {
        let storage = Storage::local(std::env::temp_dir())
            .unwrap()
            .signing_key("a key");
        let secret = b"a key";
        let link = |expires: u64| {
            let mut mac = mac(secret);
            mac.update(message("k/x.pdf", "x.pdf", true, expires).as_bytes());
            let sig = hex(&mac.finalize().into_bytes());
            Request {
                query: format!("name=x.pdf&exp={expires}&sig={sig}"),
                ..Request::default()
            }
        };
        let key = Some("k/x.pdf");
        assert!(storage.checked(&link(now() + 60), key).is_some());
        assert!(storage.checked(&link(now() - 1), key).is_none());
    }
}
