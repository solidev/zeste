//! What a user reads and changes of themselves, what signing up asks.

use super::User;

/// The signed-in user, `GET /auth/me`.
#[zeste::serializer(model = User, fields(id, username, email, full_name, is_staff), mandatory(id))]
pub struct MeOut;

/// What they change, `PATCH /auth/me`.
#[zeste::input(model = User, fields(full_name))]
pub struct MeIn;

/// Signing up, `POST /auth/register`, with a `password`.
#[zeste::input(model = User, fields(username, email, full_name))]
pub struct RegisterIn;
