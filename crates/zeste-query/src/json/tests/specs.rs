//! A wagon's `specs`, a JSON column, and its node written by hand as
//! `#[derive(JsonPaths)]` writes it.

#![allow(dead_code, reason = "a column's keys, not all asked for")]

use serde::{Deserialize, Serialize};

use crate::json::{Json, JsonAt, JsonPaths, JsonRoot};
use crate::path::{NotNull, Nullity, Prefix};
use crate::testing::Wagon;

/// What the column holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Specs {
    pub seats: i64,
    pub name: String,
    /// `#[serde(default)]`.
    pub doors: i32,
    pub note: Option<f64>,
    /// `#[serde(default = "…")]`.
    pub floor: i64,
    pub comfort: Comfort,
    pub storages: Vec<i64>,
    pub by_kind: std::collections::BTreeMap<String, i64>,
    pub extra: serde_json::Value,
}

/// A nested struct.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Comfort {
    pub level: i16,
}

pub(super) struct SpecsAt<N>(JsonAt<Specs, N>);
pub(super) struct ComfortAt<N>(JsonAt<Comfort, N>);

impl JsonPaths for Specs {
    type At<N: Nullity> = SpecsAt<N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> SpecsAt<N> {
        SpecsAt(at)
    }
}

impl JsonPaths for Comfort {
    type At<N: Nullity> = ComfortAt<N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> ComfortAt<N> {
        ComfortAt(at)
    }
}

impl<N> std::ops::Deref for SpecsAt<N> {
    type Target = JsonAt<Specs, N>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<N> std::ops::Deref for ComfortAt<N> {
    type Target = JsonAt<Comfort, N>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<N: Nullity> SpecsAt<N> {
    pub fn seats(&self) -> <i64 as JsonPaths>::At<N> {
        self.0.key::<i64>("seats")
    }
    pub fn name(&self) -> <String as JsonPaths>::At<N> {
        self.0.key::<String>("name")
    }
    pub fn doors(&self) -> <i32 as JsonPaths>::At<N> {
        self.0.key_or::<i32>("doors")
    }
    pub fn note(&self) -> <Option<f64> as JsonPaths>::At<N> {
        self.0.key::<Option<f64>>("note")
    }
    pub fn floor(&self) -> <i64 as JsonPaths>::At<N::OrNull> {
        self.0.key_null::<i64>("floor")
    }
    pub fn comfort(&self) -> <Comfort as JsonPaths>::At<N> {
        self.0.key::<Comfort>("comfort")
    }
    pub fn storages(&self) -> <Vec<i64> as JsonPaths>::At<N> {
        self.0.key_or::<Vec<i64>>("storages")
    }
    pub fn by_kind(&self) -> <std::collections::BTreeMap<String, i64> as JsonPaths>::At<N> {
        self.0
            .key::<std::collections::BTreeMap<String, i64>>("by_kind")
    }
    pub fn extra(&self) -> <serde_json::Value as JsonPaths>::At<N> {
        self.0.key::<serde_json::Value>("extra")
    }
}

impl<N: Nullity> ComfortAt<N> {
    pub fn level(&self) -> <i16 as JsonPaths>::At<N> {
        self.0.key::<i16>("level")
    }
}

/// The column, as the `Model` derive gives it.
pub(super) fn specs() -> JsonRoot<Specs, NotNull> {
    JsonRoot::new(Prefix::root::<Wagon>().col_as::<Json<Specs>, NotNull>("specs"))
}
