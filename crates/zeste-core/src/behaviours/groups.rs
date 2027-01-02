//! The behaviours' columns, as field groups. They are there without the
//! feature `behaviours` too (`behaviours_off.rs`): a model that includes one is then
//! told which feature it needs, and no more.

/// A group of the behaviours.
#[cfg(feature = "behaviours")]
macro_rules! group {
    (pub $name:ident $fields:tt) => {
        crate::field_group!(pub $name $fields);
    };
}

/// A group of the behaviours, whose feature is not on.
#[cfg(not(feature = "behaviours"))]
macro_rules! group {
    (pub $name:ident $fields:tt) => {
        crate::field_group!(
            #[off("behaviours")]
            pub $name $fields
        );
    };
}

// `created` and `updated`, for [`Tracking`]. (`#[with_fields(zeste::behaviours::tracking)]`)
group!(
    pub tracking {
        #[column(db_default = "now()")]
        pub created: ::zeste::db::jiff::Timestamp,
        #[column(db_default = "now()")]
        pub updated: ::zeste::db::jiff::Timestamp,
    }
);

// `flags`, for [`Flags`]. (`#[with_fields(zeste::behaviours::flags)]`)
group!(
    pub flags {
        #[column(max_length = 30, db_default = "'{}'")]
        pub flags: Vec<String>,
    }
);

// `content_src` and `content_html`, for [`Content`]. (`#[with_fields(zeste::behaviours::content)]`)
group!(
    pub content {
        #[column(db_default = "''")]
        pub content_src: String,
        #[column(db_default = "''")]
        pub content_html: String,
    }
);
