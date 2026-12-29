//! The accounts' API: what a signed-in user reads and changes of
//! themselves, at zeste-auth's `/auth/me` (`Auth::me::<MeOut, MeIn>()`, in
//! the application's `app()`), and what someone signing up gives, at
//! `/auth/register` (`Auth::registration::<RegisterIn>()`).

use accounts_models::User;

// ANCHOR: me
/// The signed-in user, as `GET /auth/me` answers them.
#[zeste::serializer(
    model = User,
    fields(id, username, email, is_staff, home_station),
    mandatory(id)
)]
pub struct MeOut {
    /// The station they live near: what the timetable shows first.
    pub home_station_id: _,
}

/// What a user changes of themselves (`PATCH /auth/me`): their email and
/// their station. Not their name, nor their flags.
#[zeste::input(model = User, fields(email, home_station))]
pub struct MeIn;
// ANCHOR_END: me

// ANCHOR: register
/// What someone signing up gives (`POST /auth/register`), with their
/// `password`, which zeste-auth reads itself: a name, an address (zeste-auth
/// requires it, to mail the token that activates the account), and the
/// station they live near if they want.
#[zeste::input(model = User, fields(username, email, home_station))]
pub struct RegisterIn {
    #[input(validate = username_characters)]
    pub username: _,
}

/// Django's `UnicodeUsernameValidator`: letters, digits and `@.+-_`.
fn username_characters(name: &str) -> Result<(), String> {
    match name
        .chars()
        .all(|c| c.is_alphanumeric() || "@.+-_".contains(c))
    {
        true => Ok(()),
        false => Err(
            "Enter a valid username. This value may contain only letters, numbers, and \
                      @/./+/-/_ characters."
                .to_owned(),
        ),
    }
}
// ANCHOR_END: register
