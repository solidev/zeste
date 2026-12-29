//! actions.md: an action that answers rows of its own (`#[derive(Row)]`),
//! one that answers a struct computed in Rust (`#[derive(JsonSchema)]`),
//! and what the OpenAPI document says of them.

use std::collections::BTreeMap;

use network_models::{Note, NoteId, Reply, ReplyId};
use serde::Serialize;
use zeste::api::{Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::{JsonSchema, Resource, Serializer, actions};

use crate::show;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Reply)]
pub struct ReplyOut {
    #[field(mandatory)]
    pub id: Option<ReplyId>,
    pub text: Option<String>,
}

#[derive(Resource)]
#[resource(model = Reply, path = "replies", out = ReplyOut, query = Query::new(), actions)]
#[rule(anyone)]
pub struct ReplyResource;

// ANCHOR: row
/// A reply, with its note and its station.
#[derive(Debug, Row)]
#[row(of = Reply)]
pub struct ReplyLine {
    pub id: ReplyId,
    #[row(from = note.id)]
    pub note: NoteId,
    pub text: String,
    /// The station the note is about.
    #[row(from = note.station.name, name = "station")]
    pub station_name: String,
}

#[actions]
impl ReplyResource {
    /// The replies to the notes on a station.
    #[action(GET)]
    pub async fn on_station(ctx: &Ctx, #[query] code: String) -> Result<Vec<ReplyLine>, ApiError> {
        let query = Query::<Reply>::new()
            .filter(Reply::note().station().code().eq(code))
            .select(ReplyLine::columns())
            .order_by([Reply::id().asc()]);
        Ok(ctx.db.rows(&query).await?)
    }
}
// ANCHOR_END: row

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Note)]
pub struct NoteOut {
    #[field(mandatory)]
    pub id: Option<NoteId>,
}

#[derive(Resource)]
#[resource(model = Note, path = "notes", out = NoteOut, query = Query::new(), actions)]
#[rule(anyone)]
pub struct NoteResource;

// ANCHOR: plain
/// How the notes on a station stand.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NotesSummary {
    /// The station's code.
    pub code: String,
    pub standing: Standing,
    /// The replies, by the text of the note they answer.
    pub replies: BTreeMap<String, Vec<String>>,
    /// The last reply; absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
}

/// Whether the station's notes have replies.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// No note has a reply yet.
    Unanswered,
    /// At least one note has a reply.
    Answered,
}

#[actions]
impl NoteResource {
    /// How the notes on a station stand.
    #[action(GET)]
    pub async fn summary(ctx: &Ctx, #[query] code: String) -> Result<NotesSummary, ApiError> {
        let query = Query::<Reply>::new()
            .filter(Reply::note().station().code().eq(code.clone()))
            .select((Reply::note().text(), Reply::text()))
            .order_by([Reply::id().asc()]);
        let mut replies: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut latest = None;
        for (note, reply) in ctx.db.rows(&query).await? {
            replies.entry(note).or_default().push(reply.clone());
            latest = Some(reply);
        }
        let standing = match replies.is_empty() {
            true => Standing::Unanswered,
            false => Standing::Answered,
        };
        Ok(NotesSummary {
            code,
            standing,
            replies,
            latest,
        })
    }
}
// ANCHOR_END: plain

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    db.batch_execute(
        "INSERT INTO network_note (id, text, station_id)
             VALUES ('01936b2e-7a40-7000-8000-000000000001', 'The lift is out of order', 1);
         INSERT INTO network_reply (note_id, text)
             VALUES ('01936b2e-7a40-7000-8000-000000000001', 'Repaired on Monday'),
                    ('01936b2e-7a40-7000-8000-000000000001', 'Out of order again');",
    )
    .await?;
    let ctx = Ctx::new(db.clone(), None);
    let answer = ReplyResource::on_station(&ctx, "PAR".to_owned()).await?;
    show::text(
        "answers-row",
        &format!("{}\n", zeste::api::serde_json::to_string_pretty(&answer)?),
    );

    let document = zeste::Application::new("railway", "1")
        .api(Api::new("network").resource::<ReplyResource>())
        .openapi();
    let said = zeste::api::serde_json::json!({
        "paths": { "/replies/on_station": { "get": { "responses": { "200":
            document["paths"]["/replies/on_station"]["get"]["responses"]["200"] } } } },
        "components": { "schemas": {
            "ReplyLine": document["components"]["schemas"]["ReplyLine"] } },
    });
    show::text(
        "answers-openapi",
        &format!("{}\n", zeste::api::serde_json::to_string_pretty(&said)?),
    );

    let answer = NoteResource::summary(&ctx, "PAR".to_owned()).await?;
    show::text(
        "answers-plain",
        &format!("{}\n", zeste::api::serde_json::to_string_pretty(&answer)?),
    );
    let document = zeste::Application::new("railway", "1")
        .api(Api::new("network").resource::<NoteResource>())
        .openapi();
    let said = zeste::api::serde_json::json!({
        "paths": { "/notes/summary": { "get": { "responses": { "200":
            document["paths"]["/notes/summary"]["get"]["responses"]["200"] } } } },
        "components": { "schemas": {
            "NotesSummary": document["components"]["schemas"]["NotesSummary"],
            "Standing": document["components"]["schemas"]["Standing"] } },
    });
    show::text(
        "answers-plain-openapi",
        &format!("{}\n", zeste::api::serde_json::to_string_pretty(&said)?),
    );
    Ok(())
}
