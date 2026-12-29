//! Models of the book's own, for what the sample has no column of. Their
//! DDL is what `zeste schema` prints (`zeste::db::schema::ddl`); some are
//! created in the database of the examples, to be read and written.

#![allow(dead_code)]

use zeste::db::jiff::Timestamp;
use zeste::db::jiff::civil::{Date, DateTime};
use zeste::prelude::*;

/// A product with free attributes: a `jsonb` column.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_product")]
pub struct Product {
    pub id: ProductId,
    #[column(max_length = 100)]
    pub name: String,
    pub extra: Json,
    pub sizes: Vec<i32>,
}

// ANCHOR: provider
/// A provider and what its bills say of it: a typed JSON column.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_provider")]
pub struct Provider {
    pub id: ProviderId,
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub stats: Json<ProviderStats>,
}

/// What the nightly task writes in `stats`.
#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProviderStats {
    /// Bill lines of the last six months.
    #[serde(default)]
    pub billitems_6m: i64,
    /// The products it billed.
    #[serde(default)]
    pub products: Vec<ProductId>,
    /// Amounts by gamme (`1G`, `4G`…).
    #[serde(default)]
    pub gammes: std::collections::BTreeMap<String, i64>,
}
// ANCHOR_END: provider

// ANCHOR: everything
/// One field per type zeste knows.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_everything")]
pub struct Everything {
    pub id: EverythingId,
    pub big: i64,
    pub int: i32,
    pub small: i16,
    pub double: f64,
    pub single: f32,
    pub flag: bool,
    pub body: String,
    pub maybe: Option<String>,
    #[column(max_length = 50)]
    pub short: String,
    pub day: Date,
    pub moment: Timestamp,
    pub local: DateTime,
    pub data: Json,
    pub tags: Vec<String>,
    #[column(max_length = 20)]
    pub codes: Vec<String>,
    pub numbers: Vec<i64>,
    pub maybe_list: Option<Vec<i32>>,
    pub raw: zeste::db::types::Bytes,
    #[column(sql = "inet")]
    pub address: zeste::db::types::Inet,
    #[column(max_length = 200)]
    pub photo: Option<zeste::db::types::File>,
    pub r#type: String,
}
// ANCHOR_END: everything

// ANCHOR: order-status
/// Where an order is: Django's `models.TextChoices`.
#[derive(Debug, Clone, Default, PartialEq, Eq, TextChoices)]
pub enum OrderStatus {
    #[default]
    #[choice("draft", "Draft")]
    Draft,
    #[choice("sent", "Sent")]
    Sent,
    /// No label: the variant's name, spaced ("Paid in full").
    #[choice("paid")]
    PaidInFull,
}
// ANCHOR_END: order-status

// ANCHOR: order
#[derive(Debug, Clone, Model)]
#[model(table = "lab_order")]
pub struct Order {
    pub id: OrderId,
    #[column(max_length = 10, db_default = "'draft'")]
    pub status: OrderStatus,
}
// ANCHOR_END: order

// ANCHOR: kept-status
/// The same choices, and the values the table held before them.
#[derive(Debug, Clone, Default, PartialEq, Eq, TextChoices)]
pub enum KeptStatus {
    #[default]
    #[choice("draft", "Draft")]
    Draft,
    #[choice("sent", "Sent")]
    Sent,
    #[choice("paid", "Paid in full")]
    Paid,
    #[choice(other)]
    Other(String),
}
// ANCHOR_END: kept-status

/// The same table, read with the enum that keeps other values.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_order")]
pub struct KeptOrder {
    pub id: KeptOrderId,
    #[column(max_length = 10, db_default = "'draft'")]
    pub status: KeptStatus,
}

// ANCHOR: level
/// A level stored as a `smallint`: a type of one's own that is not a text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Low = 1,
    High = 2,
}

/// How a level is sent to the database.
impl zeste::query::ToValue for Level {
    fn to_value(self) -> zeste::query::Value {
        zeste::query::Value::Int(self as i64)
    }
}

/// How a level is read from a row.
impl<'a> zeste::db::FromSql<'a> for Level {
    fn from_sql(
        ty: &zeste::db::Type,
        raw: &'a [u8],
    ) -> Result<Level, Box<dyn std::error::Error + Sync + Send>> {
        match <i16 as zeste::db::FromSql>::from_sql(ty, raw)? {
            1 => Ok(Level::Low),
            2 => Ok(Level::High),
            other => Err(format!("not a level: {other}").into()),
        }
    }

    fn accepts(ty: &zeste::db::Type) -> bool {
        <i16 as zeste::db::FromSql>::accepts(ty)
    }
}

#[derive(Debug, Clone, Model)]
#[model(table = "lab_alarm")]
pub struct Alarm {
    pub id: AlarmId,
    #[column(sql = "smallint", db_default = "1")]
    pub level: Level,
}
// ANCHOR_END: level

// ANCHOR: tag
#[derive(Debug, Clone, Model)]
#[model(table = "lab_tag")]
pub struct Tag {
    pub id: TagId,
    pub name: String,
}
// ANCHOR_END: tag

// ANCHOR: k3
#[derive(Debug, Clone, Model)]
#[model(table = "lab_k3", pk = "number")]
pub struct K3 {
    pub number: i32,
}
// ANCHOR_END: k3

// ANCHOR: country
#[derive(Debug, Clone, Model)]
#[model(table = "lab_country", pk = "code", manual_key)]
pub struct Country {
    #[column(max_length = 2)]
    pub code: String,
    pub name: String,
}
// ANCHOR_END: country

// ANCHOR: k2
#[derive(Debug, Clone, Model)]
#[model(table = "lab_k2", manual_key)]
pub struct K2 {
    pub id: K2Id,
}
// ANCHOR_END: k2

// ANCHOR: country-named
#[derive(Debug, Clone, Model)]
#[model(
    table = "lab_country_named",
    pk = "code",
    manual_key,
    key_name = "lab_country_code_pk"
)]
pub struct CountryNamed {
    #[column(max_length = 2)]
    pub code: String,
}
// ANCHOR_END: country-named

// ANCHOR: keys
/// The options of a foreign key, one per field.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_keyed")]
pub struct Keyed {
    pub id: KeyedId,
    #[fk(Tag, on_delete = set_null, name = editor)]
    pub editor_tag_id: Option<TagId>,
    #[fk(Tag, on_delete = restrict, deferred)]
    pub reviewer_id: Option<TagId>,
    #[fk(Tag, unindexed)]
    pub other_id: Option<TagId>,
    #[fk(Tag, on_delete = cascade, in_code)]
    pub coded_id: Option<TagId>,
    #[fk(Tag, on_delete = restrict, constraint = "lab_keyed_named_fk", index = "lab_keyed_named_ix")]
    pub named_id: TagId,
    #[fk(Country)]
    #[column(max_length = 2)]
    pub country_id: Option<String>,
}
// ANCHOR_END: keys

// ANCHOR: profile
#[derive(Debug, Clone, Model)]
#[model(table = "lab_profile")]
pub struct Profile {
    pub id: ProfileId,
    #[fk(Tag, on_delete = cascade)]
    #[column(unique)]
    pub tag_id: TagId,
}
// ANCHOR_END: profile

// ANCHOR: article
#[derive(Debug, Clone, Model)]
#[model(table = "lab_article")]
#[index(on(author_id, published))]
#[index(name = "lab_article_title_lower_idx", sql = "(lower(title))")]
#[unique(on(author_id), where = "NOT published", index, name = "lab_article_one_draft_idx", variant = OneDraft)]
#[index(name = "lab_article_words_idx", sql = "USING gin (words)")]
#[unique(on(author_id, title))]
#[unique(
    name = "lab_article_ref_uniq",
    on(reference, version),
    nulls_not_distinct
)]
#[check(name = "lab_article_version_check", sql = "version > 0")]
pub struct Article {
    pub id: ArticleId,
    pub title: String,
    pub published: bool,
    pub words: Vec<String>,
    pub reference: Option<String>,
    pub version: i32,
    #[fk(Tag, on_delete = cascade)]
    pub author_id: TagId,
}
// ANCHOR_END: article

// ANCHOR: options
/// The options of `#[column]`, one per field.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_options")]
pub struct Options {
    pub id: OptionsId,
    #[column(max_length = 50)]
    pub short: String,
    #[column(max_length = 20)]
    pub codes: Vec<String>,
    #[column(db_default = "'draft'", max_length = 10)]
    pub status: String,
    #[column(db_default = "0")]
    pub count: i32,
    #[column(db_default = "false")]
    pub archived: bool,
    #[column(db_default = "now()")]
    pub created: Timestamp,
    #[column(db_default = "CURRENT_DATE")]
    pub borrowed_on: Date,
    #[column(db_default = "'{}'")]
    pub labels: Vec<String>,
    #[column(db_default = "'{}'::jsonb")]
    pub extra: Json,
    #[column(unique, max_length = 20)]
    pub code: String,
    #[column(unique = "lab_options_slug_uniq", max_length = 20)]
    pub slug: String,
    #[column(index)]
    pub rank: i32,
    #[column(index = "lab_options_score_idx")]
    pub score: i32,
    pub body: String,
    #[column(generated = "md5(body)")]
    pub body_hash: String,
}
// ANCHOR_END: options

// ANCHOR: m2m
/// An article and its tags: a many-to-many relation, through a link table.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_post")]
#[m2m(name = tags, model = Tag, through = "lab_post_tags", from = "post_id", to = "tag_id")]
pub struct Post {
    pub id: PostId,
    pub title: String,
}
// ANCHOR_END: m2m

// ANCHOR: note-label
/// What a note is marked with; a table may hold older marks.
#[derive(Debug, Clone, Default, PartialEq, Eq, TextChoices)]
pub enum NoteLabel {
    #[default]
    #[choice("urgent", "Urgent")]
    Urgent,
    #[choice("later", "Later")]
    Later,
    #[choice("private", "Private")]
    Private,
    #[choice(other)]
    Other(String),
}

/// A note and its labels: an array of choices.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_note")]
pub struct Note {
    pub id: NoteId,
    #[column(max_length = 20)]
    pub labels: Vec<NoteLabel>,
}
// ANCHOR_END: note-label

// ANCHOR: note-strict
/// The same choices, keeping nothing else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum StrictLabel {
    #[default]
    #[choice("urgent", "Urgent")]
    Urgent,
    #[choice("later", "Later")]
    Later,
    #[choice("private", "Private")]
    Private,
}

#[derive(Debug, Clone, Model)]
#[model(table = "lab_note")]
pub struct StrictNote {
    pub id: StrictNoteId,
    #[column(max_length = 20)]
    pub labels: Vec<StrictLabel>,
}

/// What a client writes on a note.
#[derive(Debug, zeste::Input)]
#[input(model = StrictNote)]
pub struct NoteIn {
    pub labels: Option<Vec<StrictLabel>>,
}
// ANCHOR_END: note-strict

// ANCHOR: visit
/// A visit, in a database of its own.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_visit", database = "stats")]
pub struct Visit {
    pub id: VisitId,
    pub path: String,
}
// ANCHOR_END: visit
