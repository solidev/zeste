//! The accounts: the lab's own user model, and how its users sign in,
//! sign up and read themselves (`/auth/…`, zeste-auth's).

mod group;
mod serializers;
mod user;

pub use group::{Group, GroupId, groups};
pub use serializers::{MeIn, MeOut, RegisterIn};
pub use user::{User, UserId};

use zeste::schema::Table;
use zeste_auth::{Auth, Links};

/// The tables of the accounts.
pub fn schema() -> Vec<Table> {
    vec![Table::of::<User>(), Table::of::<Group>()]
}

// ANCHOR: auth
/// Signing in on the lab's own users. The codes, the resets and the
/// activations go through the application's mailer.
pub fn auth() -> Auth<User> {
    let auth = Auth::<User>::from_env() // ZESTE_JWT_SECRET
        // Without it, a secret everyone knows: to try the example, not to
        // deploy it.
        .unwrap_or_else(|_| Auth::new("the example's secret, for development only"))
        .groups(groups());
    // ANCHOR: me
    // `GET` and `PATCH /auth/me`, by the lab's own serializer and input.
    let auth = auth.me::<MeOut, MeIn>();
    // ANCHOR_END: me
    // ANCHOR: registration
    // `POST /auth/register`.
    let auth = auth.registration::<RegisterIn>();
    // ANCHOR_END: registration
    // ANCHOR: links
    auth.links(
        Links::base("https://app.example.com")
            // One of its own for a kind of mail.
            .reset("https://app.example.com/#/password?user={username}&token={token}"),
    )
    // ANCHOR_END: links
}
// ANCHOR_END: auth
