//! The plugin's routes in the application's OpenAPI document, under the tag
//! `auth`: their bodies, their answers, who may call them; only the parts
//! the application mounts. Given to `Setup::describe` by `Routes::mount`.
//!
//! [`describe`] adds the parts in the order the routes are mounted; each
//! part's paths are written in `openapi/paths.rs`, by a [`Described`] that
//! holds what they share: the schemas they answer (`tokens`, `detail`…) and
//! [`Described::operation`], which writes an operation as every route of
//! the plugin has it (its tag, who may call it, the `429` of the attempts,
//! the `401` of a route that needs a user).

mod api_tokens;
mod paths;

use serde_json::{Value, json};
use zeste::api::TrailingSlash;
use zeste::api::openapi::Document;

use super::{AuthUser, Config};

/// The routes, in the OpenAPI document: their bodies and their answers.
pub(super) fn describe<U: AuthUser>(mut document: Document, config: &Config<U>) -> Document {
    // The application's serializer and inputs first: their schemas go to
    // the document's components.
    let me_schemas = config
        .me
        .as_ref()
        .map(|me| (me.schemas)(document.components()));
    let register_schema = config
        .registration
        .as_ref()
        .map(|registration| (registration.schema)(document.components()));
    // The routes follow the application's trailing slash (`/auth/token/`).
    let described = Described::new(config, document.trailing_slash());
    let parts = &config.parts;
    document = document.group("auth", "Signing in").tag(
        "auth",
        "Signing in",
        "Tokens, by a password or a code sent by mail: send the access token as \
         `Authorization: Bearer <access>`. Who the signed-in user is, their password, \
         signing out.",
    );
    document = described.tokens(document);
    if parts.me {
        document = described.me(document, me_schemas);
    }
    if let Some(input) = register_schema {
        document = described.register(document, input);
    }
    if config.verify_email && config.me.is_some() && parts.me {
        document = described.email_confirm(document);
    }
    if parts.password {
        document = described.password(document);
    }
    if parts.logout {
        document = described.logout(document);
    }
    if parts.codes {
        document = described.codes(document);
    }
    if parts.reset {
        document = described.reset(document);
    }
    if parts.activation {
        document = described.activation(document);
    }
    if config.api_tokens {
        document = described.api_tokens(document);
    }
    document
}

/// What the plugin's paths share: the configuration, the application's
/// trailing slash, and the schemas several routes answer or read.
struct Described<'c, U: AuthUser> {
    config: &'c Config<U>,
    slash: TrailingSlash,
    /// A sign-in name: `username`, or an address.
    username: Value,
    /// `{access, refresh}`.
    tokens: Value,
    /// `{success}`.
    success: Value,
    /// `{detail}`.
    detail: Value,
    /// simplejwt's refusal of a token: `{detail, code}`.
    token_refused: Value,
    /// The messages of each field, by its name.
    fields: Value,
    /// The `400` of a field missing.
    missing: Value,
}

/// One operation, as [`Described::operation`] writes it.
struct Op<'s> {
    /// Its `operationId` after `auth_`; also what says whether the
    /// attempts are counted.
    id: &'s str,
    summary: &'s str,
    description: &'s str,
    /// The route reads the signed-in user (an access token).
    signed_in: bool,
    /// Its body, read as JSON or as a form.
    body: Option<Value>,
    /// The `200` answer.
    ok: Value,
    /// The other answers, by their status.
    refusals: Value,
}

impl<'c, U: AuthUser> Described<'c, U> {
    /// The shared schemas, written once.
    fn new(config: &'c Config<U>, slash: TrailingSlash) -> Described<'c, U> {
        let prefix = config.prefix.as_str();
        let detail = object(json!({ "detail": { "type": "string" } }), &["detail"]);
        let fields = json!({
            "type": "object",
            "description": "The messages of each field, by its name.",
            "additionalProperties": { "type": "array", "items": { "type": "string" } },
        });
        Described {
            config,
            slash,
            username: text("The user's name, or an email address."),
            tokens: object(
                json!({
                    "access": text("The token to send as `Authorization: Bearer <access>`."),
                    "refresh": text(&format!("The token that gets a new access token at `{prefix}/token/refresh`.")),
                }),
                &["access", "refresh"],
            ),
            success: object(json!({ "success": { "type": "boolean" } }), &["success"]),
            token_refused: object(
                json!({ "detail": { "type": "string" }, "code": { "type": "string" } }),
                &["detail"],
            ),
            missing: answer("A field is missing.", &fields),
            detail,
            fields,
        }
    }

    /// The path of a route: below the prefix, with the application's
    /// trailing slash.
    fn at(&self, path: &str) -> String {
        self.slash.apply(&format!("{}{path}", self.config.prefix))
    }

    /// The prefix, as the descriptions name the other routes.
    fn prefix(&self) -> &str {
        &self.config.prefix
    }

    /// An operation of the plugin: tagged `auth`, who may call it (`x-allowed`,
    /// the bearer security of a route that needs a user, its `401`), the
    /// `429` of a route whose attempts are counted, its body read as JSON
    /// or a form.
    fn operation(&self, op: Op<'_>) -> Value {
        let mut responses = json!({ "200": op.ok });
        // The routes the limits on attempts count.
        let counted = match op.id {
            "token_refresh" | "me" | "logout" | "logout_all" | "tokens" | "tokens_create"
            | "tokens_revoke" => false,
            // A change of address mails it.
            "me_update" => self.config.verify_email,
            _ => true,
        };
        if counted {
            responses["429"] = self.too_many();
        }
        if let (Some(all), Value::Object(more)) = (responses.as_object_mut(), op.refusals) {
            all.extend(more);
        }
        if op.signed_in {
            responses["401"] = answer(
                "Not signed in: no access token, or one invalid or expired.",
                &self.detail,
            );
        }
        let who = match op.signed_in {
            true => "Who may call it: authenticated.",
            false => "Anyone may call it.",
        };
        let mut operation = json!({
            "operationId": format!("auth_{}", op.id),
            "summary": op.summary,
            "description": format!("{}\n\n{who}", op.description),
            "tags": ["auth"],
            "x-allowed": [if op.signed_in { "authenticated" } else { "anyone" }],
        });
        if op.signed_in {
            operation["security"] = json!([{ "bearer": [] }]);
        }
        if let Some(body) = op.body {
            operation["requestBody"] = json!({
                "required": true,
                "content": {
                    "application/json": { "schema": body.clone() },
                    "application/x-www-form-urlencoded": { "schema": body },
                },
            });
        }
        operation["responses"] = responses;
        operation
    }

    /// The `429` of too many attempts, with its `Retry-After`.
    fn too_many(&self) -> Value {
        let mut refused = answer(
            "Too many attempts (`.attempts(..)`, 5 a minute per account and per address by \
             default): `Retry-After` says when one will be let through.",
            &self.detail,
        );
        refused["headers"] = json!({
            "Retry-After": {
                "description": "The seconds to wait before the next attempt.",
                "schema": { "type": "integer" },
            },
        });
        refused
    }
}

/// A string, described.
fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

/// An object of `properties`, the `required` ones named.
fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

/// An answer in JSON of `schema`.
fn answer(description: &str, schema: &Value) -> Value {
    json!({ "description": description, "content": { "application/json": { "schema": schema } } })
}

/// The body of an operation that reads JSON only (the application's
/// input, not a form): written before the answers, where
/// [`Described::operation`] writes a body.
fn json_only(operation: &mut Value, schema: Value) {
    let responses = operation["responses"].take();
    operation["requestBody"] = json!({
        "required": true,
        "content": { "application/json": { "schema": schema } },
    });
    operation["responses"] = responses;
}
