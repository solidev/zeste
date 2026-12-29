//! Tokens: the JWTs a sign-in gives (simplejwt's claims), and the reset
//! and activation tokens of mails (Django's `PasswordResetTokenGenerator`).

use hmac::{Hmac, KeyInit, Mac};
use jiff::Timestamp;
use jiff::civil::{DateTime, date};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// What a JWT of zeste-auth says: simplejwt's claims, so that Django and
/// zeste accept each other's tokens.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// `access` or `refresh`.
    pub token_type: String,
    /// When it expires, in seconds since 1970.
    pub exp: i64,
    /// When it was issued, in seconds since 1970: what the blacklist's marks
    /// compare.
    pub iat: i64,
    /// Its id, random: what signing out refuses.
    pub jti: String,
    /// The user's id, as text (simplejwt writes it so).
    pub user_id: String,
    /// The audience, when the plugin has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aud: Option<String>,
    /// The issuer, when the plugin has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iss: Option<String>,
    /// The application's, and the crate's (`su`, `master`, `by_ip`).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Signs and checks the JWTs.
#[derive(Clone)]
pub struct Jwt {
    secret: Vec<u8>,
    audience: Option<String>,
    issuer: Option<String>,
}

/// A token's id: 16 random bytes, in hex.
fn jti() -> String {
    let bytes: [u8; 16] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Jwt {
    /// Signs with `secret` (HS256); the tokens carry and must carry
    /// `audience` and `issuer`, when given.
    pub fn new(secret: &[u8], audience: Option<String>, issuer: Option<String>) -> Jwt {
        Jwt {
            secret: secret.to_vec(),
            audience,
            issuer,
        }
    }

    /// A token of `kind` (`access`, `refresh`) for the user `user`, valid
    /// for `seconds`.
    pub fn make(
        &self,
        kind: &str,
        user: impl Into<zeste::query::UserKey>,
        seconds: i64,
        extra: Map<String, Value>,
    ) -> String {
        self.make_at(
            kind,
            user.into(),
            Timestamp::now().as_second(),
            seconds,
            extra,
        )
    }

    /// The same, issued at `iat` (seconds since 1970), valid `seconds` from
    /// now.
    #[allow(
        clippy::expect_used,
        reason = "signing with HS256 and a secret of bytes cannot fail, nor writing these claims as JSON"
    )]
    pub fn make_at(
        &self,
        kind: &str,
        user: zeste::query::UserKey,
        iat: i64,
        seconds: i64,
        extra: Map<String, Value>,
    ) -> String {
        let claims = Claims {
            token_type: kind.to_owned(),
            exp: Timestamp::now().as_second() + seconds,
            iat,
            jti: jti(),
            user_id: user.to_string(),
            aud: self.audience.clone(),
            iss: self.issuer.clone(),
            extra,
        };
        jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(&self.secret),
        )
        .expect("an HS256 token is always written")
    }

    /// The claims of a token of `kind`, signed with the secret, not
    /// expired, with the audience and the issuer expected.
    pub fn check(&self, token: &str, kind: &str) -> Option<Claims> {
        let mut validation = Validation::new(Algorithm::HS256);
        match &self.audience {
            Some(audience) => validation.set_audience(&[audience]),
            None => validation.validate_aud = false,
        }
        if let Some(issuer) = &self.issuer {
            validation.set_issuer(&[issuer]);
        }
        let claims = jsonwebtoken::decode::<Claims>(
            token,
            &DecodingKey::from_secret(&self.secret),
            &validation,
        )
        .ok()?
        .claims;
        (claims.token_type == kind).then_some(claims)
    }
}

/// Does a bearer token look like a JWT (three base64url parts)? Another
/// one goes to the application's own authenticator.
pub fn looks_like_jwt(token: &str) -> bool {
    let parts: Vec<&str> = token.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

// ---------------------------------------------------------------------------
// Django's reset tokens.

/// Django's salt of the reset tokens' key: the same tokens as Django's.
const KEY_SALT: &str = "django.contrib.auth.tokens.PasswordResetTokenGenerator";

/// What a reset token is made from: the user's state, so that a token
/// stops working once the password changes or the user signs in.
#[derive(Debug, Clone, Copy)]
pub struct State<'a> {
    /// The user's key.
    pub id: zeste::query::UserKey,
    /// The password's hash: a new password voids the token.
    pub password: &'a str,
    /// The last sign-in: signing in voids the token.
    pub last_login: Option<Timestamp>,
    /// The address (empty for none): a new address voids the token.
    pub email: &'a str,
}

/// The seconds since 2001-01-01 of `now`, in the clock Django reads
/// (`datetime.now()`: the process's local time).
pub fn seconds(now: DateTime) -> i64 {
    const EPOCH: DateTime = date(2001, 1, 1).at(0, 0, 0, 0);
    now.duration_since(EPOCH).as_secs()
}

/// `n` in base 36, as Django writes a reset token's time.
fn base36(mut n: i64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n < 36 {
        return (DIGITS[n.max(0) as usize] as char).to_string();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    out.into_iter().map(char::from).collect()
}

/// The number `text` writes in base 36; none for anything else.
fn from_base36(text: &str) -> Option<i64> {
    if text.is_empty() || text.len() > 13 {
        return None;
    }
    i64::from_str_radix(text, 36).ok()
}

/// Django's token for `user` at `timestamp` (seconds since 2001), keyed
/// by `secret` (Django's `SECRET_KEY`).
#[allow(clippy::expect_used, reason = "HMAC takes a key of any length")]
pub fn reset_token(user: State<'_>, timestamp: i64, secret: &str) -> String {
    let login = user
        .last_login
        .map(|at| at.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();
    let value = format!(
        "{}{}{}{}{}",
        user.id, user.password, login, timestamp, user.email
    );
    let key = Sha256::digest(format!("{KEY_SALT}{secret}").as_bytes());
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("any key");
    mac.update(value.as_bytes());
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let every_other: String = hex.chars().step_by(2).collect();
    format!("{}-{every_other}", base36(timestamp))
}

/// Is `token` one Django (or zeste) made for `user`, at most `timeout`
/// seconds ago, by the clock `now`?
pub fn check_reset_token(
    user: State<'_>,
    token: &str,
    secret: &str,
    now: i64,
    timeout: i64,
) -> bool {
    let Some((ts, _)) = token.split_once('-') else {
        return false;
    };
    let Some(timestamp) = from_base36(ts) else {
        return false;
    };
    let expected = reset_token(user, timestamp, secret);
    crate::password::constant_eq(expected.as_bytes(), token.as_bytes())
        && now - timestamp <= timeout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn djangos_reset_tokens() {
        // From Django 6.0.6's PasswordResetTokenGenerator, with
        // SECRET_KEY = "zeste-test-secret", at 815000000 s after 2001.
        let mut user = State {
            id: 42.into(),
            password: "pbkdf2_sha256$1000$abc$xyz",
            last_login: Some(
                "2026-11-16T10:00:00Z".parse::<Timestamp>().unwrap()
                    + jiff::SignedDuration::from_micros(123456),
            ),
            email: "ana@example.org",
        };
        assert_eq!(
            reset_token(user, 815000000, "zeste-test-secret"),
            "dh8a0w-6a59227f23cb438f80fca74c7b554201"
        );
        assert!(check_reset_token(
            user,
            "dh8a0w-6a59227f23cb438f80fca74c7b554201",
            "zeste-test-secret",
            815000000 + 100,
            259200
        ));
        // Too late, or the password changed: refused.
        assert!(!check_reset_token(
            user,
            "dh8a0w-6a59227f23cb438f80fca74c7b554201",
            "zeste-test-secret",
            815000000 + 259201,
            259200
        ));
        user.last_login = None;
        assert_eq!(
            reset_token(user, 815000000, "zeste-test-secret"),
            "dh8a0w-86a1cd5a91ffee0af52b82f779deb082"
        );
        user.password = "pbkdf2_sha256$1000$abc$other";
        assert!(!check_reset_token(
            user,
            "dh8a0w-86a1cd5a91ffee0af52b82f779deb082",
            "zeste-test-secret",
            815000000,
            259200
        ));
        assert!(!check_reset_token(
            user,
            "nonsense",
            "zeste-test-secret",
            0,
            1
        ));
    }

    #[test]
    fn jwts() {
        let jwt = Jwt::new(b"secret", Some("shop".into()), Some("shop".into()));
        let token = jwt.make("access", 7, 300, Map::new());
        assert!(looks_like_jwt(&token));
        let claims = jwt.check(&token, "access").unwrap();
        assert_eq!(claims.user_id, "7");
        assert!(jwt.check(&token, "refresh").is_none());
        assert!(
            Jwt::new(b"other", Some("shop".into()), Some("shop".into()))
                .check(&token, "access")
                .is_none()
        );
        assert!(
            Jwt::new(b"secret", Some("x".into()), None)
                .check(&token, "access")
                .is_none()
        );
        let expired = jwt.make("access", 7, -120, Map::new());
        assert!(jwt.check(&expired, "access").is_none());
        assert!(!looks_like_jwt("root-token"));
    }
}
