//! The personal API tokens' routes, described: listed, made, revoked.

use serde_json::{Value, json};
use zeste::api::openapi::Document;

use super::{Described, Op, answer, object, text};
use crate::AuthUser;

impl<U: AuthUser> Described<'_, U> {
    /// `tokens`, `tokens/{id}`: a user's personal API tokens.
    pub(super) fn api_tokens(&self, document: Document) -> Document {
        let shown = shown();
        let mut made = shown.clone();
        made["properties"]["token"] =
            text("The token, shown this once: send it as `Authorization: Bearer <token>`.");
        made["required"] = json!([
            "id",
            "name",
            "prefix",
            "created",
            "expires",
            "last_used",
            "read_only",
            "paths",
            "token"
        ]);
        let listed = self.operation(Op {
            id: "tokens",
            summary: "Lists the user's API tokens",
            description: "The signed-in user's personal API tokens, the newest first: never \
                          the tokens themselves.",
            signed_in: true,
            body: None,
            ok: answer("The tokens.", &json!({ "type": "array", "items": shown })),
            refusals: json!({}),
        });
        let mut create = self.operation(Op {
            id: "tokens_create",
            summary: "Makes an API token",
            description: "A personal API token for a script or another service: its text is \
                          in the answer, once; the server keeps its hash only.",
            signed_in: true,
            body: Some(object(
                json!({
                    "name": text("What it is for, 1 to 100 characters."),
                    "days": { "type": ["integer", "null"], "minimum": 1, "maximum": 3650, "description": "Its life in days; none: until it is revoked." },
                    "read_only": { "type": ["boolean", "null"], "description": "It may only read: a call that writes is refused (403)." },
                    "paths": { "type": ["array", "null"], "maxItems": 20, "items": { "type": "string", "pattern": "^/" }, "description": "The paths it may call, by prefix (`/api/documents`): another is refused (403). Every path when none." },
                }),
                &["name"],
            )),
            ok: answer("Made.", &made),
            refusals: json!({ "400": answer("The name, the days, or the scope refused.", &self.fields) }),
        });
        // Created: 201, not 200.
        let ok = create["responses"]["200"].take();
        if let Some(responses) = create["responses"].as_object_mut() {
            responses.remove("200");
            responses.insert("201".to_owned(), ok);
        }
        let mut revoke = self.operation(Op {
            id: "tokens_revoke",
            summary: "Revokes an API token",
            description: "One of the signed-in user's tokens, refused from now on.",
            signed_in: true,
            body: None,
            ok: Value::Null,
            refusals: json!({ "404": answer("Not one of the user's tokens.", &self.detail) }),
        });
        if let Some(responses) = revoke["responses"].as_object_mut() {
            responses.remove("200");
            responses.insert("204".to_owned(), json!({ "description": "Revoked." }));
        }
        revoke["parameters"] = json!([{ "name": "id", "in": "path", "required": true, "schema": { "type": "integer" } }]);
        document
            .path(&self.at("/tokens"), "get", listed)
            .path(&self.at("/tokens"), "post", create)
            .path(&self.at("/tokens/{id}"), "delete", revoke)
    }
}

/// A token as the list shows it: never the token itself.
fn shown() -> Value {
    object(
        json!({
            "id": { "type": "integer" },
            "name": text("What the token is for."),
            "prefix": text("Its first characters, to tell it apart."),
            "created": { "type": "string", "format": "date-time" },
            "expires": { "type": ["string", "null"], "format": "date-time" },
            "last_used": { "type": ["string", "null"], "format": "date-time", "description": "When it was last used, to the hour." },
            "read_only": { "type": "boolean", "description": "It may only read (GET, HEAD, OPTIONS)." },
            "paths": { "type": "array", "items": { "type": "string" }, "description": "The paths it may call, by prefix; every path when empty." },
        }),
        &[
            "id",
            "name",
            "prefix",
            "created",
            "expires",
            "last_used",
            "read_only",
            "paths",
        ],
    )
}
