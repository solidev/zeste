//! The migrations of `zeste_auth` for a user model keyed by a UUID
//! (`migrations-uuid`): written by `make` from [`migrations_uuid`]'s
//! tables, checked here to be what those tables are.
//!
//! To write them again after a change of the tables:
//! `ZESTE_AUTH_MAKE=1 cargo test -p zeste-auth --lib migrations_uuid`.

#[cfg(test)]
mod tests {
    use zeste::migrations::{NoRename, make, pending_changes};

    use crate::migrations_uuid;

    #[test]
    fn the_uuid_tables_have_their_migrations() {
        let domains = [migrations_uuid()];
        if std::env::var("ZESTE_AUTH_MAKE").is_ok() {
            make(&domains, &mut NoRename, None).expect("the uuid migrations");
            return;
        }
        let pending = pending_changes(&domains, &mut NoRename).expect("the uuid migrations");
        assert!(
            pending.is_empty(),
            "zeste_auth's uuid tables changed without a migration: ZESTE_AUTH_MAKE=1 cargo test -p zeste-auth --lib migrations_uuid ({pending:?})"
        );
    }

    #[test]
    fn the_uuid_tables_key_users_by_uuid() {
        let domain = migrations_uuid();
        for table in &domain.tables {
            let user = table.columns.iter().find(|c| c.name == "user_id");
            assert_eq!(user.map(|c| c.sql_type), Some("uuid"), "{}", table.name);
        }
        for table in &crate::migrations().tables {
            let user = table.columns.iter().find(|c| c.name == "user_id");
            assert_eq!(user.map(|c| c.sql_type), Some("bigint"), "{}", table.name);
        }
    }
}
