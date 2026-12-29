//! The six operations a resource may answer, and which ones it does.
//!
//! A resource has `list` and `retrieve`; `create`, `update` and
//! `partial_update` when it has an input; `destroy` with
//! `#[resource(delete)]`. `#[resource(without(..))]` takes some of them
//! away (update without create, as a DRF view made of `UpdateModelMixin`
//! and not `CreateModelMixin`). The routes stay: a method the resource does
//! not answer is a 405, with an `Allow` header, to a caller its rules admit
//! (the others get the rules' 401 or 403, as DRF checks the permissions
//! first), and the OpenAPI document leaves it out.

#[cfg(test)]
mod tests;

/// A set of the six operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operations(u8);

impl Operations {
    /// None.
    pub const NONE: Operations = Operations(0);
    /// `GET /<path>`.
    pub const LIST: Operations = Operations(1);
    /// `GET /<path>/{id}`.
    pub const RETRIEVE: Operations = Operations(1 << 1);
    /// `POST /<path>`.
    pub const CREATE: Operations = Operations(1 << 2);
    /// `PUT /<path>/{id}`.
    pub const UPDATE: Operations = Operations(1 << 3);
    /// `PATCH /<path>/{id}`.
    pub const PARTIAL_UPDATE: Operations = Operations(1 << 4);
    /// `DELETE /<path>/{id}`.
    pub const DESTROY: Operations = Operations(1 << 5);

    /// Each operation, its rule name, its method, and whether it is on the
    /// collection (`/<path>`) or on an object (`/<path>/{id}`).
    const ALL: [(Operations, &'static str, &'static str, bool); 6] = [
        (Operations::LIST, "list", "GET", true),
        (Operations::RETRIEVE, "retrieve", "GET", false),
        (Operations::CREATE, "create", "POST", true),
        (Operations::UPDATE, "update", "PUT", false),
        (Operations::PARTIAL_UPDATE, "partial_update", "PATCH", false),
        (Operations::DESTROY, "destroy", "DELETE", false),
    ];

    /// What a resource has before `without(..)`: the reads, the writes
    /// with an input, the deletion with `delete`.
    pub const fn of(writes: bool, delete: bool) -> Operations {
        let mut bits = Operations::LIST.0 | Operations::RETRIEVE.0;
        if writes {
            bits |= Operations::CREATE.0 | Operations::UPDATE.0 | Operations::PARTIAL_UPDATE.0;
        }
        if delete {
            bits |= Operations::DESTROY.0;
        }
        Operations(bits)
    }

    /// These and `other`'s.
    pub const fn union(self, other: Operations) -> Operations {
        Operations(self.0 | other.0)
    }

    /// These less `other`'s.
    pub const fn without(self, other: Operations) -> Operations {
        Operations(self.0 & !other.0)
    }

    /// Has it every operation of `other`?
    pub const fn has(self, other: Operations) -> bool {
        self.0 & other.0 == other.0
    }

    /// The operation of a rule name (`partial_update`), if it is one of
    /// the six.
    pub fn named(name: &str) -> Option<Operations> {
        Operations::ALL
            .iter()
            .find(|(_, n, _, _)| *n == name)
            .map(|(op, ..)| *op)
    }

    /// The rule names of the operations it has.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        Operations::ALL
            .into_iter()
            .filter(move |(op, ..)| self.has(*op))
            .map(|(_, name, ..)| name)
    }

    /// The methods answered on the path of `operation`, for the `Allow`
    /// header of a 405: on `/<path>` for a list or a create, on
    /// `/<path>/{id}` otherwise.
    pub fn allowed_beside(self, operation: Operations) -> Vec<&'static str> {
        let collection = Operations::ALL
            .iter()
            .any(|(op, _, _, on_collection)| *op == operation && *on_collection);
        let mut methods: Vec<&'static str> = Operations::ALL
            .iter()
            .filter(|(op, _, _, on_collection)| *on_collection == collection && self.has(*op))
            .map(|(_, _, method, _)| *method)
            .collect();
        methods.dedup();
        methods
    }
}
