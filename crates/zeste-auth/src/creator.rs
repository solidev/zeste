//! The users the tests (`t.user(..)`) and `createsuperuser` create, in the
//! model `U`: one `INSERT` of the columns the model has, then the user's
//! groups.

use zeste::api::{ApiError, BoxFuture, Identity};
use zeste::prelude::SqlValue as Value_;
use zeste::prelude::*;

use super::authenticator::identity_of;
use super::users::user_by_id;
use super::{AuthUser, Creator};

impl<U: AuthUser> zeste::api::CreateUsers for Creator<U> {
    fn create<'a>(
        &'a self,
        db: &'a Db,
        user: &'a zeste::api::NewUser,
    ) -> BoxFuture<'a, Result<Identity, ApiError>> {
        Box::pin(async move {
            let (columns, values) = self.row(user)?;
            let id = insert::<U>(db, &columns, &values).await?;
            for slug in &user.groups {
                self.config.groups.add(db, id, slug).await?;
            }
            let created = user_by_id::<U>(db, id).await?.ok_or(ApiError::NotFound)?;
            identity_of(&self.config, db, &created).await
        })
    }
}

impl<U: AuthUser> Creator<U> {
    /// The columns and values of the new user's row: the name, the
    /// address, the password hashed, the flags the model has; an error
    /// when what is asked (an address, staff, a superuser, inactive) has
    /// no column in the model.
    fn row(
        &self,
        user: &zeste::api::NewUser,
    ) -> Result<(Vec<&'static str>, Vec<Value_>), ApiError> {
        let has = |column: &str| U::COLUMNS.contains(&column);
        let missing = |what: &str, column: &str| {
            ApiError::Internal(format!(
                "{what} user: the user model `{}` has no column `{column}`",
                U::TABLE
            ))
        };
        let login = U::LOGIN.first().copied().unwrap_or("username");
        let mut columns = vec![login];
        let mut values = vec![Value_::Text(user.username.clone())];
        if let Some(email) = &user.email {
            let column = U::EMAIL.filter(|c| has(c));
            let column = column.ok_or_else(|| missing("an email for a", "email"))?;
            // A user named by their address: one column, one value.
            if column != login {
                columns.push(column);
                values.push(Value_::Text(email.clone()));
            } else if *email != user.username {
                return Err(ApiError::Internal(format!(
                    "the users of `{}` are named by their address (`{column}`): two were given, \
                     `{}` and `{email}`",
                    U::TABLE,
                    user.username
                )));
            }
        }
        if let Some(password) = &user.password {
            columns.push(U::PASSWORD);
            let hash = self.hashers.hash(password).map_err(ApiError::Internal)?;
            values.push(Value_::Text(hash));
        }
        for (wanted, column, what) in [
            (user.is_staff, "is_staff", "a staff"),
            (user.is_superuser, "is_superuser", "a superuser"),
        ] {
            match (wanted, has(column)) {
                (true, false) => return Err(missing(what, column)),
                (_, true) => {
                    columns.push(column);
                    values.push(Value_::Bool(wanted));
                }
                (false, false) => {}
            }
        }
        if let Some(column) = U::CONFIRMED.filter(|_| self.confirmed) {
            columns.push(column);
            values.push(Value_::Bool(true));
        }
        if !user.is_active {
            let column = U::IS_ACTIVE.ok_or_else(|| missing("an inactive", "is_active"))?;
            columns.push(column);
            values.push(Value_::Bool(false));
        }
        Ok((columns, values))
    }
}

/// Inserts the row into the user model's table: its key.
async fn insert<U: AuthUser>(
    db: &Db,
    columns: &[&str],
    values: &[Value_],
) -> Result<zeste::query::UserKey, ApiError> {
    let sql = format!(
        "INSERT INTO \"{}\" ({}) VALUES ({}) RETURNING \"{}\"",
        U::TABLE,
        columns
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", "),
        (1..=columns.len())
            .map(|i| format!("${i}"))
            .collect::<Vec<_>>()
            .join(", "),
        U::PK,
    );
    let rows: Vec<(zeste::query::UserKey,)> = db.query_sql(&sql, values).await?;
    db.wrote(U::TABLE);
    rows.first()
        .map(|r| r.0)
        .ok_or_else(|| ApiError::Internal(format!("the insert into `{}` gave no key", U::TABLE)))
}
