//! What a behaviour needs and does not write (`Flags`' `flags`): an input
//! generated from the model offers it, the creation writes what the
//! client sent, and the model's default when it sent nothing.

use serde_json::json;
use zeste::Input;
use zeste::api::Behaviour;
use zeste::behaviours::Flags;
use zeste::query::Value as Sql;

/// The models, in a module of their own, as a crate's `models.rs`.
pub mod models {
    use zeste::prelude::*;

    /// `flags` with a Rust default, as Django's `default=list`.
    #[derive(Debug, Clone, Model)]
    #[model(table = "bw_tag")]
    pub struct Tag {
        pub id: TagId,
        #[column(max_length = 20)]
        pub code: String,
        #[column(max_length = 30, default = Vec::new())]
        pub flags: Vec<String>,
    }

    /// `flags` from the field group: the database's default.
    #[zeste::with_fields(zeste::behaviours::flags)]
    #[derive(Debug, Clone, Model)]
    #[model(table = "bw_label")]
    pub struct Label {
        pub id: LabelId,
        #[column(max_length = 20)]
        pub code: String,
    }
}

use models::{Label, Tag};

#[zeste::serializer(model = Tag)]
pub struct TagOut;

#[zeste::input(model = Tag, fields = all)]
pub struct TagIn;

#[derive(zeste::Resource)]
#[resource(model = Tag, path = "tags", out = TagOut, input = TagIn, behaviours(Flags))]
#[rule(anyone)]
pub struct TagResource;

#[zeste::serializer(model = Label)]
pub struct LabelOut;

#[zeste::input(model = Label, fields = all)]
pub struct LabelIn;

#[derive(zeste::Resource)]
#[resource(model = Label, path = "labels", out = LabelOut, input = LabelIn, behaviours(Flags))]
#[rule(anyone)]
pub struct LabelResource;

/// The flags of a creation, once `Flags` has run on it.
async fn created_flags<R, I>(input: &I) -> Option<Sql>
where
    R: zeste::api::Resource,
    I: Input<Model = R::Model>,
{
    let ctx = super::request(None);
    let insert = <Flags as Behaviour<R>>::creating(&ctx, input.insert())
        .await
        .unwrap();
    insert.literal("flags").cloned()
}

#[tokio::test]
async fn flags_sent_are_written() {
    let input = TagIn::parse(&json!({"code": "a", "flags": ["night", "fast"]}), false).unwrap();
    let sent = Sql::TextArray(vec!["night".to_owned(), "fast".to_owned()]);
    assert_eq!(created_flags::<TagResource, _>(&input).await, Some(sent));
}

#[tokio::test]
async fn flags_not_sent_take_the_model_default() {
    // A Rust default: the input writes it.
    let input = TagIn::parse(&json!({"code": "a"}), false).unwrap();
    let empty = Sql::TextArray(Vec::new());
    assert_eq!(created_flags::<TagResource, _>(&input).await, Some(empty));
    // A database default: nothing is written, the database fills it.
    let input = LabelIn::parse(&json!({"code": "a"}), false).unwrap();
    assert_eq!(created_flags::<LabelResource, _>(&input).await, None);
}

#[test]
fn what_the_behaviours_write() {
    assert!(<Flags as Behaviour<TagResource>>::WRITES.is_empty());
    assert_eq!(<Flags as Behaviour<TagResource>>::COLUMNS, ["flags"]);
    let generated: Vec<_> = TagIn::GENERATED.iter().map(|(column, _)| *column).collect();
    assert!(generated.contains(&"flags"), "{generated:?}");
}
