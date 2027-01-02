//! The plugin's install: the services it gives (the known groups, the
//! users of the tests, the passwords), its tables, the authenticator, the
//! routes and their OpenAPI description (`Routes::mount`, `routes.rs`), the
//! checks `zeste check` runs, and the commands (`commands.rs`), in that
//! order.

use std::sync::Arc;

use zeste::api::{Plugin, Setup, TableGenerations};
use zeste::mail::Mailer;
use zeste::prelude::*;

use super::password::Pbkdf2;

use super::{
    Auth, AuthUser, Authenticator, Config, Creator, IdentityCache, Passwords, Routes, commands,
    migrations_for,
};

impl<U: AuthUser> Plugin for Auth<U> {
    fn install(self, setup: &mut Setup<'_>) {
        setup.catalogue(&crate::messages::CATALOGUE);
        setup.variables(&[
            "ZESTE_JWT_SECRET",
            "ZESTE_AUTH_SECRET_KEY",
            "ZESTE_JWT_AUDIENCE",
            "ZESTE_JWT_ISSUER",
            "ZESTE_AUTH_MASTER_PASSWORD_HASH",
            "ZESTE_AUTH_ITERATIONS",
            "ZESTE_AUTH_HASHER",
            "ZESTE_AUTH_LINKS",
            "ZESTE_AUTH_IDENTITY_TTL",
        ]);
        let config = Arc::new(self.config);
        services(setup, &config);
        if (config.master.is_some() || !config.by_ip.is_empty()) && !config.in_production {
            tracing::warn!(
                target: "zeste::auth",
                "a master password or a sign-in by address is on: call allow_in_production() if it is meant"
            );
        }
        if !config.verify_only {
            setup.models(migrations_for::<U>());
        }
        let cache = identity_cache(setup, &config);
        let fallback_config = config.clone();
        setup.wrap_auth(move |previous, services| {
            // The cache plugin's generations, shared by the processes,
            // when the application has it.
            if let (Some(cache), Some(shared)) = (&cache, services.get::<TableGenerations>()) {
                let _ = cache.source().shared.set(shared.0.clone());
            }
            Arc::new(Authenticator {
                config: fallback_config.clone(),
                fallback: previous,
                cache: cache.clone(),
            })
        });
        if config.verify_only {
            // The tokens are another service's: nothing to issue here.
            return;
        }
        Routes::mount(setup, &config);
        checks(setup, &config);
        commands::add(setup, &config);
    }
}

/// The identities kept, when the application keeps them: a service, and
/// the observer of the process's writes that raises its own generations.
fn identity_cache<U: AuthUser>(
    setup: &mut Setup<'_>,
    config: &Arc<Config<U>>,
) -> Option<Arc<IdentityCache>> {
    config.identity_cache.ttl?;
    let cache = Arc::new(IdentityCache::new(config.identity_cache.clone(), U::TABLE));
    setup.service_shared(cache.clone());
    setup.observe(cache.source().local.clone());
    Some(cache)
}

/// The services the plugin gives the application: the groups there are
/// (what `dbcheck` compares the rules' slugs with), the users of the tests
/// (`t.user(..)`, their passwords hashed with a few PBKDF2 iterations), and
/// [`Passwords`] (what [`passwords`](super::passwords) reads).
fn services<U: AuthUser>(setup: &mut Setup<'_>, config: &Arc<Config<U>>) {
    let groups = config.groups.clone();
    setup.service(zeste::api::KnownGroups(Arc::new(move |db: Db| {
        let groups = groups.clone();
        Box::pin(async move { groups.all(&db).await })
    })));
    setup.service(zeste::api::TestUsers(Arc::new(Creator::<U> {
        config: config.clone(),
        hashers: config.hashers.clone().with_writer(Pbkdf2::test()),
        confirmed: false,
    })));
    setup.service(Passwords::<U> {
        hashers: config.hashers.clone(),
        min_length: config.min_password,
        refresh: config.refresh,
        _user: std::marker::PhantomData,
    });
}

/// What `zeste check` reports of the plugin's configuration: the problems
/// known now (the links, the user model's columns, email verification
/// without `/me`), and, once the application is whole, a part that mails
/// without a mailer: said before the first sign-in code fails with a 500.
fn checks<U: AuthUser>(setup: &mut Setup<'_>, config: &Config<U>) {
    let mailing = mailing(config);
    let problems = problems(config);
    let warnings = warnings(config);
    setup.warnings(move |_| warnings.clone());
    setup.problems(move |app| {
        let mut problems = problems.clone();
        problems.extend(confirmed_type::<U>(app));
        if !mailing.is_empty() && app.services().get::<Mailer>().is_none() {
            problems.push(format!(
                "zeste_auth: {} send mails, and the application has no \
                 zeste::mail::Mailer: add one (`.with(Mailer::from_env()?)`), or \
                 leave them out",
                mailing.join(", ")
            ));
        }
        problems
    });
}

/// The user model's [`AuthUser::CONFIRMED`] is a column of its table, a
/// `boolean`: the problem otherwise.
fn confirmed_type<U: AuthUser>(app: &zeste::Application) -> Option<String> {
    let column = U::CONFIRMED?;
    let what = if !U::COLUMNS.contains(&column) {
        "the model has no such column".to_owned()
    } else {
        let tables = app.tables();
        let table = tables.iter().find(|table| table.name == U::TABLE)?;
        let found = table.columns.iter().find(|c| c.name == column)?;
        match found.sql_type {
            "boolean" => return None,
            other => format!("the column is a `{other}`, not a `bool`"),
        }
    };
    Some(format!(
        "zeste_auth: the user model `{}` says its confirmed address is in `{column}` \
         (AuthUser::CONFIRMED), and {what}",
        U::TABLE
    ))
}

/// What is said without being refused: a user model whose `is_active`
/// also says an address is not confirmed, so that a sign-up lets a blocked
/// account open itself again; an address changed without being confirmed.
fn warnings<U: AuthUser>(config: &Config<U>) -> Vec<String> {
    let mut warnings = Vec::new();
    if config.registration.is_some() && U::CONFIRMED.is_none() {
        warnings.push(format!(
            "zeste_auth: sign-up (.registration::<In>()) lets a blocked account activate itself \
             again: `is_active` also says that an address is to confirm. Give the user model \
             `{}` a column of its own for that: `zeste_auth::user_confirmed`, and \
             `const CONFIRMED: Option<&'static str> = Some(\"is_confirmed\")`",
            U::TABLE
        ));
    }
    let changes = config.me.as_ref().is_some_and(|me| me.writes_email) && config.parts.me;
    if changes && U::CONFIRMED.is_some() && !config.verify_email {
        warnings.push(
            "zeste_auth: PATCH /me changes the user's address, which stays said confirmed: \
             `.verify_email()` makes the new one wait for its confirmation"
                .to_owned(),
        );
    }
    warnings
}

/// The parts mounted that send a mail, as the check names them.
fn mailing<U: AuthUser>(config: &Config<U>) -> Vec<&'static str> {
    let parts = &config.parts;
    let registration = config.registration.is_some();
    [
        (parts.codes, "sign-in codes (.without_codes())"),
        (parts.reset, "password reset (.without_reset())"),
        (
            parts.activation && !registration,
            "activation (.with_activation())",
        ),
        (registration, "sign-up (.registration::<In>())"),
        (config.verify_email, "email verification (.verify_email())"),
    ]
    .into_iter()
    .filter_map(|(on, what)| on.then_some(what))
    .collect()
}

/// The configuration's problems: the links' ([`Links`](super::Links)), a
/// sign-up or an email verification on a user model without the column it
/// writes, email verification without the `PATCH /me` it checks.
fn problems<U: AuthUser>(config: &Config<U>) -> Vec<String> {
    let registration = config.registration.is_some();
    let mut problems = config.links.problems();
    let has = |column: Option<&str>| column.is_some_and(|c| U::COLUMNS.contains(&c));
    if registration && U::CONFIRMED.is_none() && !has(U::IS_ACTIVE) {
        problems.push(format!(
            "zeste_auth: sign-up (.registration::<In>()) creates an account to confirm, and the \
             user model `{}` has no column for it (AuthUser::CONFIRMED)",
            U::TABLE
        ));
    }
    for (on, what) in [
        (registration, "sign-up (.registration::<In>()) mails"),
        (
            config.verify_email,
            "email verification (.verify_email()) changes",
        ),
    ] {
        if on && !has(U::EMAIL) {
            problems.push(format!(
                "zeste_auth: {what} the user's address, and the user model `{}` has no column \
                 for it (AuthUser::EMAIL)",
                U::TABLE
            ));
        }
    }
    if config.verify_email && (config.me.is_none() || !config.parts.me) {
        problems.push(
            "zeste_auth: email verification (.verify_email()) checks the address a user \
             changes at PATCH /me, and there is none: add `.me::<Out, In>()`"
                .to_owned(),
        );
    }
    problems
}
