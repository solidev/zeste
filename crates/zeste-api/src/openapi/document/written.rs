//! The document written: its tags (every one in a group, when there are
//! groups), its info, its paths and components, and the [`Documents`]
//! that cut it by domain and by user.

use serde_json::{Map, Value, json};

use super::{Document, Group};
use crate::openapi::documents::Documents;

impl Document {
    /// The whole document, as JSON.
    pub fn build(self) -> Value {
        self.documents().into_full()
    }

    /// The document, and what cuts it by domain and by user.
    pub fn documents(self) -> Documents {
        let tags: Vec<Value> = self
            .tags
            .iter()
            .map(|tag| {
                let mut out = json!({ "name": tag.name, "x-displayName": tag.title });
                if !tag.description.is_empty() {
                    out["description"] = json!(tag.description);
                }
                out
            })
            .collect();
        // Every tag in a group: a UI that reads the groups shows no other.
        let mut groups: Vec<Group> = self
            .groups
            .iter()
            .filter(|group| !group.tags.is_empty())
            .cloned()
            .collect();
        let alone: Vec<String> = self
            .tags
            .iter()
            .filter(|tag| !self.groups.iter().any(|g| g.tags.contains(&tag.name)))
            .map(|tag| tag.name.clone())
            .collect();
        if !groups.is_empty() && !alone.is_empty() {
            match groups.iter_mut().find(|group| group.name.is_empty()) {
                Some(group) => group.tags.extend(alone),
                None => groups.push(Group {
                    name: String::new(),
                    title: self.title.clone(),
                    tags: alone,
                }),
            }
        }
        let mut info = json!({ "title": self.title, "version": self.version });
        if !self.description.is_empty() {
            info["description"] = json!(self.description);
        }
        let mut document = json!({
            "openapi": "3.1.0",
            "info": info,
            "tags": tags,
        });
        if !groups.is_empty() {
            document["x-tagGroups"] = groups
                .iter()
                .map(|group| json!({ "name": group.title, "tags": group.tags }))
                .collect();
        }
        // The schemas moved in, not written again through `json!`.
        let mut schemas: Map<String, Value> = self.components.schemas.into_iter().collect();
        let mut paths = self.paths;
        super::events::name_events(&mut paths, &mut schemas);
        document["paths"] = Value::Object(paths);
        let mut components = Map::new();
        components.insert("schemas".to_owned(), Value::Object(schemas));
        components.insert(
            "securitySchemes".to_owned(),
            json!({ "bearer": { "type": "http", "scheme": "bearer" } }),
        );
        document["components"] = Value::Object(components);
        Documents::new(document, groups, self.components.readable, self.served)
    }
}
