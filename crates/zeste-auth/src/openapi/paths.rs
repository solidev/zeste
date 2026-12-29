//! The paths of each part of the plugin, in the OpenAPI document: one
//! method of [`Described`] per part, adding its routes' operations to the
//! document ([`describe`](super::describe) calls the parts mounted).

use serde_json::{Value, json};
use zeste::api::openapi::Document;

use super::{Described, Op, answer, json_only, object, text};
use crate::AuthUser;

impl<U: AuthUser> Described<'_, U> {
    /// `token` and `token/refresh`: always there.
    pub(super) fn tokens(&self, document: Document) -> Document {
        let rotate = self.config.rotate;
        document
            .path(
                &self.at("/token"),
                "post",
                self.operation(Op {
                    id: "token",
                    summary: "Signs in with a password",
                    description: "Answers an access token and a refresh token (simplejwt's).",
                    signed_in: false,
                    body: Some(object(json!({ "username": self.username, "password": text("The password.") }), &["username", "password"])),
                    ok: answer("Signed in.", &self.tokens),
                    refusals: json!({ "400": self.missing, "401": answer("No active account with these credentials.", &self.detail) }),
                }),
            )
            .path(
                &self.at("/token/refresh"),
                "post",
                self.operation(Op {
                    id: "token_refresh",
                    summary: match rotate {
                        true => "A new access token and a new refresh token",
                        false => "A new access token",
                    },
                    description: match rotate {
                        true => "From a refresh token that is still valid, which is refused from then on.",
                        false => "From a refresh token that is still valid.",
                    },
                    signed_in: false,
                    body: Some(object(json!({ "refresh": text("The refresh token.") }), &["refresh"])),
                    ok: match rotate {
                        true => answer("New tokens.", &self.tokens),
                        false => answer(
                            "A new access token.",
                            &object(json!({ "access": text("The new access token.") }), &["access"]),
                        ),
                    },
                    refusals: json!({ "400": self.missing, "401": answer("The token is invalid, expired, or signed out.", &self.token_refused) }),
                }),
            )
    }

    /// `GET me`, and `PATCH me` with the application's input: the
    /// application's serializer and input (`schemas`), or the basic
    /// identity.
    pub(super) fn me(&self, document: Document, schemas: Option<(Value, Value)>) -> Document {
        let (out, input) = match schemas {
            Some((out, input)) => (out, Some(input)),
            None => (basic_identity::<U>(), None),
        };
        let document = document.path(
            &self.at("/me"),
            "get",
            self.operation(Op {
                id: "me",
                summary: "The signed-in user",
                description: "Who the access token signs in.",
                signed_in: true,
                body: None,
                ok: answer("The user.", &out),
                refusals: match input.is_some() {
                    // The application's serializer: the fields asked for.
                    true => json!({ "400": answer(
                        "A field asked for is not one of the answer's, or a parameter is refused.",
                        &json!({ "anyOf": [self.detail, self.fields] }),
                    ) }),
                    false => json!({}),
                },
            }),
        );
        match input {
            Some(input) => document.path(&self.at("/me"), "patch", self.me_update(&out, input)),
            None => document,
        }
    }

    /// `PATCH me`: the application's input, answered by its serializer.
    fn me_update(&self, out: &Value, input: Value) -> Value {
        let prefix = self.prefix();
        let verified = match self.config.verify_email {
            true => format!(
                "\n\nA new email address is not written: it is mailed a token, and becomes \
                 the user's at `{prefix}/email/confirm`. Until then, the answer shows the \
                 address the user had."
            ),
            false => String::new(),
        };
        let mut changed = self.operation(Op {
            id: "me_update",
            summary: "Changes the signed-in user's own fields",
            description: &format!(
                "The fields sent are changed, the others kept; answers the user.{verified}"
            ),
            signed_in: true,
            body: None,
            ok: answer("Changed.", out),
            refusals: json!({ "400": answer("A field is refused.", &self.fields) }),
        });
        json_only(&mut changed, input);
        changed
    }

    /// `register`: the application's input and a password; answers 201.
    pub(super) fn register(&self, document: Document, input: Value) -> Document {
        let prefix = self.prefix();
        let mut registered = self.operation(Op {
            id: "register",
            summary: "Signs up",
            description: &format!(
                "Creates an account, inactive, and mails it the token that activates it at \
                 `{prefix}/activate/process`. A name or an address already taken is refused."
            ),
            signed_in: false,
            body: None,
            ok: json!({
                "description": "Created: the mail is sent.",
                "content": { "application/json": { "schema": self.detail } },
            }),
            refusals: json!({ "400": answer("A field is missing or refused, the name or the address is taken, or the password is too short.", &self.fields) }),
        });
        // Created: 201, not 200.
        let created = registered["responses"]["200"].take();
        if let Some(responses) = registered["responses"].as_object_mut() {
            responses.remove("200");
            responses.insert("201".to_owned(), created);
        }
        json_only(&mut registered, input);
        document.path(&self.at("/register"), "post", registered)
    }

    /// `email/confirm`: a new address confirmed by its token.
    pub(super) fn email_confirm(&self, document: Document) -> Document {
        let prefix = self.prefix();
        document.path(
            &self.at("/email/confirm"),
            "post",
            self.operation(Op {
                id: "email_confirm",
                summary: "Confirms a new email address",
                description: &format!(
                    "With the token mailed to the address a user gave at `{prefix}/me`: it \
                     becomes theirs. A token is used once."
                ),
                signed_in: false,
                body: Some(object(json!({ "token": text("The token received.") }), &["token"])),
                ok: answer(
                    "Confirmed.",
                    &object(
                        json!({ "detail": { "type": "string" }, "email": text("The address now the user's.") }),
                        &["detail", "email"],
                    ),
                ),
                refusals: json!({ "400": answer("The token is missing, wrong or expired, or the address was taken since.", &self.fields) }),
            }),
        )
    }

    /// `password`: the signed-in user's password changed.
    pub(super) fn password(&self, document: Document) -> Document {
        document.path(
            &self.at("/password"),
            "post",
            self.operation(Op {
                id: "password",
                summary: "Changes the signed-in user's password",
                description: "The old password checked, the new one set: the user's other tokens are refused \
                              from then on, and new tokens are answered.",
                signed_in: true,
                body: Some(object(
                    json!({ "old_password": text("The password now."), "new_password": text("The new password.") }),
                    &["old_password", "new_password"],
                )),
                ok: answer(
                    "Changed: new tokens.",
                    &object(
                        json!({
                            "detail": { "type": "string" },
                            "access": text("The token to send as `Authorization: Bearer <access>`."),
                            "refresh": text("A refresh token issued after the change."),
                        }),
                        &["detail", "access", "refresh"],
                    ),
                ),
                refusals: json!({ "400": answer("A field is missing, the old password is wrong, or the new one is refused.", &self.fields) }),
            }),
        )
    }

    /// `logout` and `logout/all`.
    pub(super) fn logout(&self, document: Document) -> Document {
        document
            .path(
                &self.at("/logout"),
                "post",
                self.operation(Op {
                    id: "logout",
                    summary: "Signs out",
                    description: "The refresh token is refused from then on. The access tokens it gave stay \
                                  valid until they expire (5 minutes by default).",
                    signed_in: false,
                    body: Some(object(json!({ "refresh": text("The refresh token.") }), &["refresh"])),
                    ok: answer("Signed out.", &self.detail),
                    refusals: json!({ "400": self.missing, "401": answer("The token is invalid, expired, or signed out.", &self.token_refused) }),
                }),
            )
            .path(
                &self.at("/logout/all"),
                "post",
                self.operation(Op {
                    id: "logout_all",
                    summary: "Signs out everywhere",
                    description: "Every refresh token of the signed-in user issued until now is refused. The \
                                  access tokens stay valid until they expire (5 minutes by default).",
                    signed_in: true,
                    body: None,
                    ok: answer("Signed out everywhere.", &self.detail),
                    refusals: json!({}),
                }),
            )
    }

    /// `code` and `code/token`: sign-in codes.
    pub(super) fn codes(&self, document: Document) -> Document {
        let prefix = self.prefix();
        document
            .path(
                &self.at("/code"),
                "post",
                self.operation(Op {
                    id: "code",
                    summary: "Sends a sign-in code by mail",
                    description: &format!(
                        "The code signs in at `{prefix}/code/token`. The answer is the same \
                         whether the user exists or not."
                    ),
                    signed_in: false,
                    body: Some(object(json!({ "username": self.username }), &["username"])),
                    ok: answer("Sent, when the user exists.", &self.success),
                    refusals: json!({ "400": self.missing }),
                }),
            )
            .path(
                &self.at("/code/token"),
                "post",
                self.operation(Op {
                    id: "code_token",
                    summary: "Signs in with a code",
                    description: &format!(
                        "The code `{prefix}/code` sent by mail; answers the tokens, as \
                         `{prefix}/token` does."
                    ),
                    signed_in: false,
                    body: Some(object(
                        json!({ "username": self.username, "code": text("The code received.") }),
                        &["username", "code"],
                    )),
                    ok: answer("Signed in.", &self.tokens),
                    refusals: json!({ "400": self.missing, "401": answer("Invalid or expired code.", &self.detail) }),
                }),
            )
    }

    /// `pwreset` and `pwreset/process`: a new password by a mailed token.
    pub(super) fn reset(&self, document: Document) -> Document {
        let prefix = self.prefix();
        document
            .path(
                &self.at("/pwreset"),
                "post",
                self.operation(Op {
                    id: "pwreset",
                    summary: "Sends a token to choose a new password",
                    description: "By mail. The answer is the same whether the user exists or not.",
                    signed_in: false,
                    body: Some(object(json!({ "username": self.username }), &["username"])),
                    ok: answer("Sent, when the user exists.", &self.success),
                    refusals: json!({ "400": self.missing }),
                }),
            )
            .path(
                &self.at("/pwreset/process"),
                "post",
                self.operation(Op {
                    id: "pwreset_process",
                    summary: "Chooses a new password",
                    description: &format!(
                        "With the token `{prefix}/pwreset` sent. The user's tokens issued \
                         before are refused from then on."
                    ),
                    signed_in: false,
                    body: Some(object(
                        json!({
                            "username": self.username,
                            "token": text("The token received."),
                            "password": text("The new password."),
                        }),
                        &["username", "token", "password"],
                    )),
                    ok: answer("Changed.", &self.success),
                    refusals: json!({ "400": answer(
                        "A field is missing, the password is too short, or the token is wrong (`{\"success\": false}`).",
                        &json!({ "anyOf": [self.success, self.fields] }),
                    ) }),
                }),
            )
    }

    /// `activate` and `activate/process`: an account reactivated by a
    /// mailed token.
    pub(super) fn activation(&self, document: Document) -> Document {
        let prefix = self.prefix();
        document
            .path(
                &self.at("/activate"),
                "post",
                self.operation(Op {
                    id: "activate",
                    summary: "Sends a token to reactivate an account",
                    description: "By mail. The answer is the same whether the user exists or not.",
                    signed_in: false,
                    body: Some(object(json!({ "username": self.username }), &["username"])),
                    ok: answer("Sent, when the user exists.", &self.success),
                    refusals: json!({ "400": self.missing }),
                }),
            )
            .path(
                &self.at("/activate/process"),
                "post",
                self.operation(Op {
                    id: "activate_process",
                    summary: "Reactivates an account",
                    description: &format!("With the token `{prefix}/activate` sent."),
                    signed_in: false,
                    body: Some(object(
                        json!({ "username": self.username, "token": text("The token received.") }),
                        &["username", "token"],
                    )),
                    ok: answer("Reactivated.", &self.success),
                    refusals: json!({ "400": answer("A field is missing, or the token is wrong.", &json!({ "anyOf": [self.success, self.fields] })) }),
                }),
            )
    }
}

/// `GET me`'s answer without the application's serializer: the user's
/// key as the user model has it (an integer, a UUID).
fn basic_identity<U: AuthUser>() -> Value {
    object(
        json!({
            "id": <zeste::query::KeyOf<U> as zeste::query::Key>::schema(),
            "username": { "type": "string" },
            "email": { "type": ["string", "null"] },
            "is_staff": { "type": "boolean" },
            "is_superuser": { "type": "boolean" },
            "groups": { "type": "array", "items": { "type": "string" }, "description": "The slugs of the user's groups." },
        }),
        &[
            "id",
            "username",
            "email",
            "is_staff",
            "is_superuser",
            "groups",
        ],
    )
}
