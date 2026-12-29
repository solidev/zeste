//! The railway: zeste's sample application.
//!
//! Stations, trains, journeys and reservations. It is cut as an application
//! of any size is: per domain, a `models` crate, and where there is
//! something to put in them an `ops` crate (what the domain does, with no
//! HTTP in it) and an `api` crate (its resources).
//!
//! ```text
//! crates/
//!   network/     regions (a tree) and stations
//!   accounts/    users and groups, signing in
//!   fleet/       trains, wagons, drivers
//!   timetable/   journeys and their stops
//!   booking/     passengers, goods, reservations
//! ```
//!
//! The domains are in that order: a model points to the domains before its
//! own. The one key that points the other way (a station's manager is a
//! user) names its table, and the relation along it is declared in
//! `network-shared`, which sees both models.
//!
//! This crate names no model and no resource: it puts the domains together,
//! in [`app()`]. Its tables, its migrations, its routes and its OpenAPI
//! document follow from that value, and `main.rs` is one line: the
//! commands are zeste's (`cargo run -p sample -- help`).

pub mod jobs;

/// The keys `seed.sql` gives the rows keyed by UUIDs.
pub use booking_models::seed;

pub use accounts_models as accounts;
pub use booking_models as booking;
pub use fleet_models as fleet;
pub use network_models as network;
pub use network_shared;
pub use timetable_models as timetable;

/// The resources, by domain.
pub mod api {
    pub use accounts_api as accounts;
    pub use booking_api as booking;
    pub use fleet_api as fleet;
    pub use network_api as network;
    pub use timetable_api as timetable;
}

/// What the domains do.
pub mod ops {
    pub use accounts_ops as accounts;
    pub use booking_ops as booking;
}

/// The application without its plugins: every domain's models and API,
/// and how users sign in.
pub fn bare_app() -> zeste::Application {
    zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
        .description(
            "A railway's network, its fleet, its timetable and its reservations.\n\n\
             Reading the network and the timetable needs no account; the staff writes \
             them. A user signs in at `POST /auth/token` and sends the token it answers as \
             `Authorization: Bearer <token>`.",
        )
        .models(network_models::migrations())
        .models(accounts_models::migrations())
        .models(fleet_models::migrations())
        .models(timetable_models::migrations())
        .models(booking_models::migrations())
        .relations(network_shared::relations())
        // Statements written by hand, prepared by `zeste dbcheck`.
        .statements(booking_ops::statements())
        .api(network_api::api())
        .api(fleet_api::api())
        .api(timetable_api::api())
        .api(booking_api::api())
        .auth(accounts_ops::TokenAuth)
}

/// The application: every domain's models and API, and how users sign in.
///
/// The domains' models are given in the order they point to each other;
/// a models crate left out is reported by `check` (its tables are pointed
/// to by others').
pub fn app() -> zeste::Application {
    bare_app()
        // ANCHOR: throttle
        // Throttling: 100 requests a minute per address without a user,
        // 1000 per user, over the whole API (ZESTE_THROTTLE_ANON and
        // ZESTE_THROTTLE_USER change them, ZESTE_THROTTLE=off turns it off).
        // Counted in the cache's store below: in Redis, shared.
        .throttle(zeste::api::Throttle::anonymous("100/minute").user("1000/minute"))
        // ANCHOR_END: throttle
        // Plugins: each one is asked for, none is needed.
        .with(zeste::metrics::Metrics::new())
        // /status and /ready, with the checks of the plugins below.
        .with(zeste::health::Health::new())
        // Every call, into `zeste_audit`; a reservation with its body.
        // Before the cache, so that the calls it answers are logged too.
        .with(zeste::audit::Audit::new().body::<booking_api::reservations::ReservationResource>())
        // The stations' answers kept a minute, per user; in memory, or in
        // Redis when ZESTE_CACHE_URL says so. The trains say it themselves.
        .with(
            zeste::cache::Cache::from_env()
                .expect("ZESTE_CACHE_URL")
                .resource::<network_api::stations::StationResource>(std::time::Duration::from_secs(60)),
        )
        // The stations' photos and the lines' images: in ./media (served
        // at /media), or where ZESTE_STORAGE says (a folder, an S3 bucket).
        // Resized copies of the images on request: `…/logo--cover_256.webp`.
        .with(
            zeste::storage::Storage::from_env()
                .expect("ZESTE_STORAGE")
                .sizes(zeste::images::Sizes::new()),
        )
        // Mail: to the console, or where ZESTE_MAIL_URL says (SMTP,
        // Mailgun); a reservation is confirmed with its templates.
        .with(
            zeste::mail::Mailer::from_env()
                .expect("ZESTE_MAIL_URL")
                .from("The railway <noreply@railway.example>")
                .templates_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/mail"))
                .expect("the mail templates"),
        )
        // Lists as spreadsheets: ?format=xlsx (the stations with their own
        // columns), ?format=csv.
        .with(
            zeste::export::Xlsx::new()
                .style("count", zeste::export::Style::new().number_format("0").bold()),
        )
        .with(zeste::api::export::Csv::excel())
        // A journey's changes, pushed to the browser (`/journeys/{id}/live`).
        .with(zeste::events::Events::new())
        // Old addresses moved or gone (`zeste_redirect`), before a 404.
        .with(zeste::pages::Redirects::new())
        // The site: HTML pages for travellers, beside the API.
        .with(site())
        // Signing in, below /auth: tokens, passwords, reset, codes by mail,
        // on the railway's own users (`ZESTE_JWT_SECRET`); /auth/me answers
        // and changes a user as the accounts' API says; a refresh token is
        // used once. Anyone signs up at /auth/register (the account active
        // once the mailed token comes back), and a new address is the
        // user's once confirmed from the mail sent to it. The mails link to
        // the front end at ZESTE_AUTH_LINKS, when it is set. The sample's simple tokens (`Bearer root-token`) still
        // work: the plugin falls back on the application's authenticator
        // for a bearer that is not a JWT.
        .with(
            zeste_auth::Auth::<accounts_models::User>::from_env()
                .unwrap_or_else(|_| zeste_auth::Auth::new("railway-development-secret"))
                .groups(accounts_models::auth_groups())
                .me::<accounts_api::MeOut, accounts_api::MeIn>()
                .registration::<accounts_api::RegisterIn>()
                .verify_email()
                .rotate_refresh(),
        )
        // Jobs: journeys marked arrived every minute, queued mail. Run by
        // `cargo run -p sample -- jobs-work`.
        .with(jobs::jobs())
        // The API's documentation: /docs (Scalar) and /openapi.json, each
        // user's (what the rules let them call), unless ZESTE_DOCS=full.
        .with(zeste::docs::Docs::from_env().expect("ZESTE_DOCS"))
}

/// The railway's site: every domain's pages, one site. The stations'
/// pages are below `/site`, the API having the root.
pub fn site() -> zeste::pages::Pages {
    zeste::pages::Pages::new().merge(network_pages::pages())
}
