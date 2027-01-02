# Throttling: how many requests a client may send

Throttling refuses a client that sends too many requests in a window of
time: 100 an hour per address without an account, 1000 per user, 10 a
minute for an action that sends a mail. A refused request is answered
`429 Too Many Requests`, with a `Retry-After` header that says when the
next one will be let through.

In Django REST framework, this is the throttle classes:
`AnonRateThrottle`, `UserRateThrottle` and `ScopedRateThrottle`, their
rates in `DEFAULT_THROTTLE_RATES`, a view's own in `throttle_classes` and
`throttle_scope`. zeste has the same three kinds, written as rates on the
application and in the attributes of a resource, a view, an endpoint or
an action.

**Nothing is throttled until rates are set.** An application that says
nothing counts nothing, as in DRF.

## A first throttle

The railway sets rates for its whole API, in its application:

```rust
// sample/src/lib.rs
{{#include ../../sample/src/lib.rs:throttle}}
```

[`Throttle::anonymous`](api:zeste::api::throttle::Throttle::anonymous)
gives the rate of the requests without a user, counted per client
address. [`.user(..)`](api:zeste::api::throttle::Throttle::user) gives
the rate of each user's requests, counted per user whatever address they
come from. Superusers and staff are counted like everyone, as in DRF.

These rates make one budget for the whole API: a client's 100 requests a
minute are spread over every resource, view and endpoint that does not
say its own throttling.

A reservation's cancellation says its own rate, in its action's
attribute:

```rust
// sample/crates/booking/booking-api/src/reservations/cancel.rs
{{#include ../../sample/crates/booking/booking-api/src/reservations/cancel.rs:throttle}}
```

The eleventh cancellation of a minute is refused:

```text
{{#include ../queries-project/out/sample-throttle-cancel.txt}}
```

The body is DRF's, word for word. `Retry-After` is in seconds; a client
that waits that long is let through.

## Rates

A rate is written as in DRF: a number of requests, a `/`, and a window:
`second`, `minute`, `hour` or `day` (or their plurals). A number before
the window makes it longer: `"5/10minutes"` is 5 requests every ten
minutes.

In an attribute, the rate is read when the code compiles. A rate that
does not read is a compile error, at the string:

```rust
#[resource(model = Station, path = "stations", out = StationOut, throttle(user = "100/hr"))]
```

```text
error: `100/hr` is not a rate: write a number of requests per second, minute, hour or day (`100/hour`), or per a number of them (`5/10minutes`)
```

A rate of zero is refused too: use `throttle(none)` to take an operation
out ([below](#none)).

The application's rates are given at run time, as text or typed:
`Throttle::anonymous("100/hour")` or
`Throttle::anonymous(Rate::per_hour(100))` ([`Rate`](api:zeste::api::throttle::Rate)).
A text that does not read is said by `zeste check` and in the log when the
application starts, and that rate counts nothing:

```text
Throttle's anonymous rate: `not a rate` is not a rate: write a number of requests per second, minute, hour or day (`100/hour`), or per a number of them (`5/10minutes`)
```

## Which budget a request is counted in

Each operation is counted in one budget, chosen by the most precise
declaration:

1. the action's own `throttle(..)`: a budget of this action alone;
2. its resource's or its view's `throttle(..)`: one budget for all its
   operations and for its actions that do not say their own;
3. the application's rates: one budget for everything else.

A declaration replaces the ones above it, as a DRF view's
`throttle_classes` replace the defaults. The railway's cancellation is
counted in its own budget of 10 a minute, and not in the application's
1000.

Inside a budget, a request with a user is counted against the `user`
rate, per user; a request without one against the `anonymous` rate, per
client address. A budget without the rate a request needs does not count
it: `throttle(user = "5/minute")` leaves anonymous requests alone.

### A resource's or a view's rates

```rust
#[resource(model = Line, path = "lines", out = LineOut,
    throttle(anonymous = "20/minute", user = "200/minute"))]
```

The list, the objects, the writes and the actions of the resource share
these rates; the rest of the API keeps the application's.

### Scopes: one budget for several operations {#scopes}

A *scope* is a budget that several operations share, wherever they are
(DRF's `ScopedRateThrottle`). Each operation names it:

```rust
#[view(path = "dashboard", throttle(scope = "reports", user = "60/minute"))]
// …
#[action(GET, throttle(scope = "reports", user = "60/minute"))]
pub async fn report(ctx: &Ctx) -> Result<Report, ApiError> { … }
```

A user's 60 requests a minute are spread over the dashboard and the
report. The rates may be given once, in the application, for the
operations that name the scope without a rate:

```rust
Application::new(..)
    .throttle(Throttle::anonymous("100/hour").scope("reports", "60/minute"))

#[action(GET, throttle(scope = "reports"))]
```

A rate given with [`Throttle::scope`](api:zeste::api::throttle::Throttle::scope)
counts both kinds of request: per user, or per address without one.

### Taking an operation out {#none}

`throttle(none)` takes an operation out of throttling, whatever the
application says. The railway's signalling system reports each departure,
and a train does not wait:

```rust
// sample/crates/timetable/timetable-api/src/signals.rs
{{#include ../../sample/crates/timetable/timetable-api/src/signals.rs:throttle}}
```

What is not part of the API is never throttled: `/status`, `/ready`,
`/metrics`, `/docs`, `/openapi.json` and the files. A plugin's route is
throttled only when the plugin asks for it
([`Route::throttled`](api:zeste::api::Route::throttled)), in the
application's budget.

## How requests are counted

zeste counts with a *sliding-window counter*. Each budget keeps one counter
per client and per fixed window (a minute for `"10/minute"`). A request
is let through when the current window's count, plus the previous
window's count weighted by how much of it is still within the last
minute, stays within the rate. Thirty seconds into a minute, half of the
previous minute still counts.

This is close to DRF's sliding window (a list of the times of each
request), and keeps two numbers per client rather than a list. A refused
request is not counted, as in DRF: a client that waits `Retry-After`
seconds is let through, even if it kept trying meanwhile.

`Retry-After` can be longer than the window: a client that sent its ten
requests in the last seconds of a minute waits until enough of that
minute has slid out of the window, which may be a while into the next.

### Where the counters are kept

The counters are kept in the [cache](cache.md)'s store when the
application has the cache plugin, and in the process's memory otherwise:

- **in memory**: each process counts its own requests. Right for one
  process, and for tests.
- **in Redis** (`ZESTE_CACHE_URL=redis://…`, the feature `cache-redis`):
  every process of the application shares the counters. A client cannot
  get ten times its rate by hitting ten processes. Each count is one round
  trip to Redis (`INCR` and `EXPIRE` of the current window, `GET` of the
  previous one, pipelined).

Counting in Redis is atomic enough: two processes counting the same
client at the same moment each see the other's request.

**A store that fails lets requests through.** When Redis is down, every
request is served as if it were not throttled, and a warning is logged
under the target `zeste::throttle`. A cache never fails a request; its
counters do not either. A Redis that does not answer is not asked again
for a second, so an outage costs no time per request.

## What a client is answered

A refused request gets:

- the status `429`;
- `Retry-After: <seconds>` (RFC 9110), which clients and proxies read;
- DRF's body, `{"detail": "Request was throttled. Expected available in
  42 seconds."}`.

The refusal happens where the resource would be called, after the
request is authenticated and inside the plugins' hooks: the
[audit log](audit.md) records it with its status 429, and the
[metrics](metrics.md) count it under its resource and operation
(`zeste_requests_total{status="429",…}`). The [cache](cache.md) does not
answer it: a request kept by the cache is counted as any other.

### The `RateLimit-*` headers

When the application asks, every answer of a throttled operation says
where the client stands, in the IETF draft's headers:

```rust
.throttle(Throttle::anonymous("100/hour").user("1000/hour").rate_limit_headers())
```

`RateLimit-Limit` is the rate's count, `RateLimit-Remaining` the requests
still allowed now, `RateLimit-Reset` the seconds until the current window
ends. They are off by default: they cost nothing to compute, but they are
a draft, and they tell every client the server's rates.

### In the OpenAPI document

Every throttled operation has a `429` answer in the
[OpenAPI document](openapi.md), with its `Retry-After` header. An
operation taken out (`throttle(none)`), or an application without rates,
has none.

## Behind a proxy: the client's address {#trusted-proxies}

An anonymous request is counted by its client's address. Behind a proxy
(nginx, a load balancer), every request comes from the proxy's address;
the client's is in the `X-Forwarded-For` header the proxy adds. The
application says which proxies it believes:

```rust
use zeste::api::Proxy;

Application::new(..)
    .trusted_proxies(["10.0.0.5".parse::<Proxy>()?, "10.1.0.0/16".parse()?])
```

A [`Proxy`](api:zeste::api::Proxy) is an address or a network (`10.1.0.0/16`,
`fd00::/8`: the load balancers of a cloud, whose addresses change); an
`IpAddr` is one too. `ZESTE_TRUSTED_PROXIES` adds proxies from the
environment, comma-separated (`ZESTE_TRUSTED_PROXIES=10.0.0.0/8,
192.168.1.5`): a deployment's, beside the code's. A value that does not
parse is said by `zeste check`, and the commands refuse to run.

A request from one of them is counted by the last address of its
`X-Forwarded-For` that is not itself a trusted proxy. Each proxy appends
the address it received the request from, so the addresses on the right
were written by your proxies, and the first one by whoever sent the
request, which anyone can forge. A request from any other peer is counted
by the peer's address, whatever its headers say.

A server that listens on `[::]` has its IPv4 peers written in IPv6
(`::ffff:10.0.0.5`). zeste takes them for what they are: a proxy given as
`10.0.0.5` is recognized, and the client's address is given in IPv4.

The same setting gives zeste-auth's [limits on attempts](signing-in.md#limits)
their address, and the [audit log](audit.md) its client's, unless it was
given proxies of its own. DRF's `NUM_PROXIES` counts proxies; zeste names
them, so that a request that did not go through them cannot pretend it
did.

## Settings

Three variables change the throttling without a new build
([Settings](settings.md)):

| Variable | What it does |
| --- | --- |
| `ZESTE_THROTTLE_ANON` | the rate of requests without a user (`100/hour`), over the application's |
| `ZESTE_THROTTLE_USER` | the rate of each user's requests (`1000/hour`), over the application's |
| `ZESTE_THROTTLE` | `off` turns throttling off, whatever the rates (load tests); `on`, or nothing, as the application says |

A variable set to nothing is one not set: the application's rate applies.
`ZESTE_THROTTLE_ANON` or `ZESTE_THROTTLE_USER` turn throttling on for an
application that sets no rate of its own. A value that does not read stops
the commands, as any other setting does:

```text
ZESTE_THROTTLE=no: expected one of on, off
ZESTE_THROTTLE_USER=10 per hour: `10 per hour` is not a rate: write a number of requests per second, minute, hour or day (`100/hour`), or per a number of them (`5/10minutes`)
```

zeste-auth's limits on attempts are not turned off by `ZESTE_THROTTLE=off`:
they guard passwords, not the server's load.

## In tests

Throttling is off in a test (`#[zeste::test]`, [`Test::new`](api:zeste::testing::Test::new)),
so that the tests of an application with rates do not refuse each
other's requests. A test of the throttling turns it on with
[`t.throttle(true)`](api:zeste::testing::Test::throttle):

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:throttle}}
```

Its counters are the test's own (a state is built for each test), unless
the application counts in a Redis the tests share. zeste-auth's limits on
attempts are counted in a test too.

A client made by [`Client::new`](api:zeste::testing::Client::new) outside
`#[zeste::test]` serves the application as a server would: throttled when
the application has rates.

## What `zeste check` says

A throttle that counts nothing is likely a mistake. `zeste check` says:

- a scope named by one operation only, with no rate in the application:
  a scope is shared, so a name used once is likely misspelt;
  ```text
  /private: the action `lonely`: the scope `lonly` is named here only: a scope is a budget operations share; a misspelt name? (an operation of its own needs no scope)
  ```
- a scope without a rate anywhere, and a scope given two different rates;
- a rate on an operation no rule allows: nobody can call it;
  ```text
  /private: the action `nobody`: a rate on an operation no rule allows: nobody can call it, the rate counts nothing
  ```
- an `anonymous` rate where no rule lets an anonymous request in:
  ```text
  /private: an anonymous rate where no rule lets an anonymous request in (`rule(anyone)`): it counts nothing
  ```
- the application's rates that do not read.

## Reference

### On the application

| Method | Default | What it does |
| --- | --- | --- |
| [`Application::throttle(throttle)`](api:zeste::Application::throttle) | none: nothing throttled | the application's rates |
| [`Throttle::anonymous(rate)`](api:zeste::api::throttle::Throttle::anonymous) | | requests without a user, per address (DRF's `AnonRateThrottle`) |
| [`Throttle::new()`](api:zeste::api::throttle::Throttle::new) | | no rate: to start from `.user(..)` or `.scope(..)` |
| [`.user(rate)`](api:zeste::api::throttle::Throttle::user) | | each user's requests (`UserRateThrottle`) |
| [`.scope(name, rate)`](api:zeste::api::throttle::Throttle::scope) | | the rate of a scope named without one (`ScopedRateThrottle`) |
| [`.rate_limit_headers()`](api:zeste::api::throttle::Throttle::rate_limit_headers) | off | `RateLimit-*` on every answer of a throttled operation |
| [`Application::trusted_proxies(list)`](api:zeste::Application::trusted_proxies) | none | proxies whose `X-Forwarded-For` is believed: addresses and networks ([`Proxy`](api:zeste::api::Proxy)); `ZESTE_TRUSTED_PROXIES` adds its own |

A rate is a text (`"100/hour"`) or a [`Rate`](api:zeste::api::throttle::Rate):
`Rate::per_second(n)`, `per_minute`, `per_hour`, `per_day`, or
`Rate::new(count, seconds)`.

### In the attributes

| Attribute | Where | What it does |
| --- | --- | --- |
| `throttle(anonymous = "…", user = "…")` | `#[resource]`, `#[view]`, `#[endpoint]`, `#[action]` | rates of its own, in a budget of its own |
| `throttle(scope = "name")` | the same | counted in the scope's budget, at the application's rate of it |
| `throttle(scope = "name", user = "…")` | the same | the same, at these rates |
| `throttle(none)` | the same | not throttled |

### For plugins

| Item | What it does |
| --- | --- |
| [`Route::throttled()`](api:zeste::api::Route::throttled) | a plugin's route counted in the application's budget |
| [`AppState::throttling()`](api:zeste::api::AppState::throttling) | the throttle ([`Throttling`](api:zeste::api::throttle::Throttling)): [`count(key, rate)`](api:zeste::api::throttle::Throttling::count) counts under a key of the plugin's (zeste-auth's attempts) |
| [`AppState::client_address(request)`](api:zeste::api::AppState::client_address) | the client's address, through the trusted proxies |
| [`ClientAddress`](api:zeste::api::ClientAddress) | the same, an argument of an axum or actix-web handler |
| [`Store::hit`](api:zeste::cache::Store::hit), [`Store::take_back`](api:zeste::cache::Store::take_back) | what a cache store does for the counters |
| [`SharedCounters`](api:zeste::api::throttle::SharedCounters) | the service a plugin gives to have the throttle count in its store |

### What is not there

- Throttling by something else than the user or the address (a header, an
  API key): count with `AppState::throttling()` in a hook of your own.
- Rates per group of users, or exempt users: everyone is counted alike.
- Refusing requests when the store fails: they are let through.
