//! The application's switches, each with its default and the domains'
//! own over it: nested routes, the throttle and the trusted proxies, the
//! trailing slash, the UUID keys, the pagination and its count; its
//! title, version and description.

use super::{Api, Application};
use crate::slash::TrailingSlash;

impl Application {
    /// Whether the resources' nested forms are mounted
    /// (`nested(under = TrainResource, by = train_id)`:
    /// `/trains/{train}/wagons`): on unless this says otherwise, for every
    /// domain that does not say its own ([`Api::nested_routes`]).
    /// `ZESTE_NESTED_ROUTES=off` turns them all off. Off, they are not
    /// mounted, not in the OpenAPI document, not in `zeste routes`; the
    /// resources' own routes are served, but those of a resource that
    /// keeps its nested forms only (`flat = false`).
    #[cfg(feature = "nested-routes")]
    pub fn nested_routes(mut self, on: bool) -> Application {
        self.nested_routes = on;
        self
    }

    /// Whether `api`'s nested forms are mounted: its own setting, or the
    /// application's; never with `ZESTE_NESTED_ROUTES=off`.
    pub fn nests(&self, api: &Api) -> bool {
        #[cfg(feature = "nested-routes")]
        {
            api.nested_routes.unwrap_or(self.nested_routes) && !crate::nesting::switched_off()
        }
        #[cfg(not(feature = "nested-routes"))]
        {
            let _ = api;
            false
        }
    }

    /// The application's rates, for every operation that does not say
    /// its own (DRF's `DEFAULT_THROTTLE_RATES`):
    /// `.throttle(Throttle::anonymous("100/hour").user("1000/hour"))`.
    /// Nothing is throttled until rates are given, here, in the
    /// environment (`ZESTE_THROTTLE_ANON`, `ZESTE_THROTTLE_USER`) or on a
    /// resource, a view, an endpoint or an action; `ZESTE_THROTTLE=off`
    /// turns it all off. See [`throttle`](crate::throttle).
    pub fn throttle(mut self, throttle: crate::throttle::Throttle) -> Application {
        self.throttle = throttle;
        self
    }

    /// The application's rates, as they were given.
    pub fn throttling(&self) -> &crate::throttle::Throttle {
        &self.throttle
    }

    /// The proxies whose `X-Forwarded-For` tells a client's address
    /// (DRF's `NUM_PROXIES`, by address): the address the throttle counts
    /// anonymous requests by, zeste-auth its attempts, the audit log its
    /// entries. Without them, the address is the peer's. An address
    /// (`IpAddr`) or a [`Proxy`](crate::Proxy) (an address or a network,
    /// `"10.0.0.0/8".parse()?`); `ZESTE_TRUSTED_PROXIES` adds its own.
    pub fn trusted_proxies<P: Into<crate::Proxy>>(
        mut self,
        proxies: impl IntoIterator<Item = P>,
    ) -> Application {
        self.trusted_proxies = proxies.into_iter().map(Into::into).collect();
        self
    }

    /// Whether the paths end with a `/`: [`TrailingSlash::Never`] when
    /// nothing says (`/stations`, `/stations/3`), or
    /// [`TrailingSlash::Always`] (`/stations/`, `/stations/3/`, DRF's
    /// routers' default). Every resource, view and endpoint, of the
    /// domains that do not say theirs ([`Api::trailing_slash`]) and of the
    /// application, and the plugins' routes that follow it (zeste-auth's
    /// `/auth/token`, `/docs`, `/status`). The other form of a path is a 404:
    /// zeste does not redirect.
    pub fn trailing_slash(mut self, slash: TrailingSlash) -> Application {
        self.trailing_slash = slash;
        self
    }

    /// The application's trailing slash ([`Application::trailing_slash`]).
    pub fn slash(&self) -> TrailingSlash {
        self.trailing_slash
    }

    /// The trailing slash of `api`'s paths: its own, or the application's.
    pub fn slash_of(&self, api: &Api) -> TrailingSlash {
        api.trailing_slash.unwrap_or(self.trailing_slash)
    }

    /// Who makes the keys of the models keyed by a UUID: zeste, a version 7
    /// ordered by time (the default), or the database,
    /// `gen_random_uuid()`. One choice for the whole application.
    pub fn uuid_keys(mut self, by: zeste_query::UuidKeys) -> Application {
        self.uuid_keys = by;
        self
    }

    /// How the lists of the resources that do not say theirs are cut
    /// (`#[resource(pagination = …)]` says a resource's): by
    /// [`Pagination::Pages`](crate::Pagination::Pages) when nothing says,
    /// [`LimitOffset`](crate::Pagination::LimitOffset), or
    /// [`Cursor`](crate::Pagination::Cursor) (DRF's
    /// `DEFAULT_PAGINATION_CLASS`).
    pub fn pagination(mut self, pagination: crate::Pagination) -> Application {
        self.paging.pagination = pagination;
        self
    }

    /// How the lists of pages and of offsets count their rows, when their
    /// resource does not say (`#[resource(count = …)]`):
    /// [`Count::Exact`](crate::Count::Exact) when nothing says,
    /// [`Estimate`](crate::Count::Estimate) or [`None`](crate::Count::None).
    pub fn count(mut self, count: crate::Count) -> Application {
        self.paging.count = count;
        self
    }

    /// The most rows an export sent as its rows come (CSV) may hold: a
    /// 400 beyond, the rows counted first. None by default: a streamed
    /// export holds nothing, whatever its size. An export written whole
    /// (xlsx) is capped by its list's most rows, as before.
    pub fn export_max_rows(mut self, rows: u64) -> Application {
        self.paging.export_max_rows = Some(rows);
        self
    }

    /// The statuses of the translations its pages show
    /// (`#[zeste::i18n(status)]`): every status but `stale` by default.
    /// `Accept::only(&[Status::Reviewed])` shows reviewed translations
    /// only, the master's text elsewhere. One rule for the process: it is
    /// set when the application is built, and read by `obj.title(langs)`
    /// and `Model::i18n().title(langs)`.
    #[cfg(feature = "i18n")]
    pub fn i18n_accept(self, accept: zeste_query::i18n::Accept) -> Application {
        zeste_query::i18n::set_accept(accept);
        self
    }

    /// The application's pagination, for the resources that do not say
    /// theirs.
    pub fn paging(&self) -> crate::pagination::Paging {
        self.paging
    }

    /// What the API is, for the readers of its OpenAPI document
    /// (`info.description`, CommonMark): what it serves, how to sign in.
    pub fn description(mut self, description: &str) -> Application {
        self.description = description.to_owned();
        self
    }

    /// Its title: the OpenAPI document's.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Its version: the OpenAPI document's.
    pub fn version(&self) -> &str {
        &self.version
    }
}
