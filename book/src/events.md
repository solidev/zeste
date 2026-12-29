# Events: pushed to the browser

Some work takes a while: a job that imports a file, a train on its way.
The page that started it wants to know how it goes without asking every
second. zeste pushes it:

- **[`zeste::events`](api:zeste::events)** carries an event from the code
  that knows (a request, a [job](jobs.md) in another process) to every
  request that listens to its topic;
- **an `sse` action** sends the events of a topic to the browser as they
  come: server-sent events, which the browser reads with `EventSource`.

```text
the job (jobs-work)                    PostgreSQL                 the request (serve)        the browser
ctx.publish("run:42", &progress)  →  NOTIFY zeste_events  →  LISTEN zeste_events  →  GET /runs/42/progress
                                                               (the subscribers of "run:42")   text/event-stream
```

## Turning it on

The feature `events` of the `zeste` crate, and the plugin:

```toml
zeste = { version = "…", features = ["events"] }
```

```rust
// sample/src/lib.rs
.with(zeste::events::Events::new())
```

Nothing else: no service to run. The events travel through PostgreSQL,
which the application already has.

## Publishing

```rust
use zeste::prelude::*;   // ctx.publish, ctx.events

// sample/crates/timetable/timetable-api/src/journeys/live.rs
{{#include ../../sample/crates/timetable/timetable-api/src/journeys/live.rs:tell}}
```

`ctx.publish(topic, &value)` works on a request's `Ctx` and on a job's
`JobCtx`; `Events::publish(&db, topic, &value)` on any `Db`. A topic is
any text: name it after what changes (`journey:3`, `run:42`,
`import:2026-12`). The value is anything `Serialize`.

An event leaves **when its transaction commits**: it is sent by
PostgreSQL's `pg_notify`, through the `db` it is given. A request that
writes and publishes in its transaction (a resource's write, a hook)
sends nothing if the write fails; outside a transaction it leaves at
once.

## Listening, and sending to the browser {#sse}

An action marked `sse` answers [`Sse<T>`](api:zeste::api::Sse): a stream of
`T`, each sent as it comes.

```rust
// sample/crates/timetable/timetable-api/src/journeys/live.rs
{{#include ../../sample/crates/timetable/timetable-api/src/journeys/live.rs:events}}

// sample/crates/timetable/timetable-api/src/journeys/views.rs
#[action(GET, sse)]
pub async fn live(ctx: &Ctx, journey: Journey) -> Result<Sse<JourneyEvent>, ApiError> {
    let events = ctx.events::<Moved>(&live::topic(journey.id)).await?;
    let events = events.into_stream().map(JourneyEvent::from);
    let left = |event: &JourneyEvent| matches!(event, JourneyEvent::Left(_));
    Ok(Sse::new(events).until(left))
}
```

[`#[derive(SseEvents)]`](#names) makes each variant an event of its own
name (`moved`, `left`), its value the event's data; `JourneyEvent::from`
tells one from the other by the journey's status.

`ctx.events::<T>(topic)` subscribes: what is published on the topic from
then on, read as `T`. The action is an action like any other: **its rules,
its mode and its object are checked before the stream starts**. An
anonymous request to `/journeys/1/live` is a 401, a journey outside the
mode a 404, and no stream is opened.

What the browser receives:

```text
GET /journeys/1/live
→ 200  Content-Type: text/event-stream  Cache-Control: no-cache

event: moved
data: {"journey":1,"status":"planned","departs_at":"2030-05-01T08:05:00Z"}

event: left
data: {"journey":1,"status":"running","departs_at":"2030-05-01T08:05:00Z"}

```

```js
const live = new EventSource("/journeys/1/live");
live.addEventListener("moved", (e) => show(JSON.parse(e.data)));
live.addEventListener("left", (e) => { show(JSON.parse(e.data)); live.close(); });
```

`EventSource` sends no `Authorization` header: behind a token, sign the
browser in with a cookie, or read the stream with `fetch`, which sends
any header.

| | |
| --- | --- |
| `Sse::new(stream)` | the events of any stream of `T: Serialize` (not only `ctx.events`) |
| `.named("moved")` | each event's name (`event: moved`); unnamed, the browser's `onmessage` hears them. An [enum of events](#names) names each itself |
| `.ids(\|e\| …)` | each event's id (`id: 3`), what the browser sends back when it connects again ([Resuming](#resuming)) |
| `.retry(d)` | `retry: <ms>` first: how long the browser waits before it connects again (about 3 seconds by default) |
| `.until(\|e\| …)` | ends the stream after the first event it accepts (that event is sent) |
| `.timeout(d)` | ends it after `d`: an hour by default. `EventSource` then connects again |
| `.keep_alive(d)` | a comment (`: keep-alive`) after `d` without an event: 15 seconds by default, so that a proxy does not close a quiet connection |

The stream also ends when its events end, and when the client goes (its
subscription is dropped). Behind nginx, `X-Accel-Buffering: no` (in the
answer) keeps nginx from holding the events back.

## Events by name {#names}

A stream of several kinds of events (a job's progress, a line of its
log, its end) is an enum, `#[derive(SseEvents)]`: each variant an event,
its name the variant's in snake case, its value the event's data.

```rust
#[derive(Debug, Clone, zeste::SseEvents)]
pub enum JobEvent {
    Progress(Progress),   // event: progress   data: {"done":3,"of":10}
    Line(String),         // event: line       data: "page 3 read"
    #[sse(name = "finished")]
    Done,                 // event: finished   data: null
}
```

- A variant holds **one value** (a type with a JSON schema) **or none**
  (its data `null`: the browser dispatches no event without data).
  Fields of their own go in a struct.
- `#[sse(name = "…")]` names an event otherwise; two events of one name,
  a name with a space, do not compile.
- The derive writes `Serialize` and `JsonSchema`: do not derive them
  beside it. Outside a stream the value is `{"progress": {…}}`; an
  action not marked `sse` that answers one does not compile.
- `.named(..)` is for a stream of one type: an event of an enum names
  itself.
- A job that publishes the enum itself (`ctx.publish(topic, &event)`),
  read by the action (`ctx.events::<JobEvent>(..)`), derives
  `serde::Deserialize` with `#[serde(rename_all = "snake_case")]` (and
  `#[serde(rename = "…")]` beside a `#[sse(name = "…")]`): it reads what
  the derive writes.

```js
const run = new EventSource("/projects/1/runs/7/events");
run.addEventListener("progress", (e) => bar(JSON.parse(e.data)));
run.addEventListener("line", (e) => log(JSON.parse(e.data)));
run.addEventListener("finished", () => run.close());
```

## Resuming a stream {#resuming}

A stream ends (its `timeout`, a proxy, the network) and the browser's
`EventSource` connects again by itself, sending the id of the last event
it received in `Last-Event-ID`. zeste keeps no event (an event is a
nudge): the action is given that id and starts from there, from the
application's own state.

```rust
use futures_util::StreamExt as _; // .chain
use std::time::Duration;

#[action(GET, sse, path = "runs/{run}/events")]
pub async fn events(
    ctx: &Ctx,
    project: Project,
    #[path] run: i64,
    last: LastEventId,
) -> Result<Sse<JobEvent>, ApiError> {
    // Subscribed first, so that nothing published meanwhile is lost.
    let events = ctx.events::<JobEvent>(&format!("run:{run}")).await?;
    // Where the run stands (the application's progress table, or
    // `Jobs::state_of`), sent first when the browser has not seen it.
    let since = last.0.and_then(|id| id.parse::<u32>().ok());
    let now = runs::progress_of(ctx, &project, run).await?;
    let first = (since != Some(now.done)).then(|| JobEvent::Progress(now));
    let stream = futures_util::stream::iter(first).chain(events.into_stream());
    Ok(Sse::new(stream)
        .ids(JobEvent::step) // the application's: `fn step(&self) -> String`
        .retry(Duration::from_secs(5))
        .until(|e| matches!(e, JobEvent::Done)))
}
```

- **`last: LastEventId`** is an argument recognized by its type, as
  `Uploads`: `LastEventId(Option<String>)`, `None` on a first
  connection. Only an `sse` action takes it; another does not compile.
- **The ids are the application's** (the step reached, a row's key):
  `.ids(..)` gives each event its own. An id with a line break cannot be
  sent: the event goes without one, and a warning is logged.
- A browser sends `Last-Event-ID` only once an event had an id: a stream
  without `.ids(..)` is always a first connection.
- `crates/zeste/tests/sse_resume.rs` resumes a run's steps after the last
  id, through the test client (`client.header("last-event-id", "2")`)
  and axum.

## In the OpenAPI document {#document}

The action's answer is `text/event-stream`, each event's data under
`itemSchema` (OpenAPI 3.2's name for it), always a component (an event
type written inline becomes `{OperationId}Event`). A stream of one type
names it in the operation's `x-sse-event`:

```json
"get": { "operationId": "stations_moves",
  "responses": { "200": { "content": { "text/event-stream": {
    "schema": { "type": "string", "description": "Server-sent events: each event's data is a `Moved`." },
    "itemSchema": { "$ref": "#/components/schemas/Moved" } } } } },
  "x-sse-event": "Moved" }
```

An enum of events maps each name to its component in `x-sse-events`
(an inline one becomes `{OperationId}{Name}`, `JobsEventsLine`), and
`itemSchema` is a `oneOf` of them:

```json
"get": { "operationId": "journeys_live",
  "responses": { "200": { "content": { "text/event-stream": {
    "schema": { "type": "string", "description": "Server-sent events, each named (`event:`), its data: `moved` (a `Moved`), `left` (a `Moved`)." },
    "itemSchema": { "oneOf": [ { "$ref": "#/components/schemas/Moved" } ] } } } } },
  "x-sse-events": { "moved": "Moved", "left": "Moved" } }
```

A tool of OpenAPI 3.1 (openapi-typescript) reads only `schema`: the
answer is a string to it. The events' types are still there for a front
end, by their names: `components["schemas"]["Moved"]` types what
`JSON.parse(event.data)` gives ([A typed client](openapi.md#typescript)).

## How it works, and its limits {#limits}

Each process listens on **one connection of its own** (`LISTEN
zeste_events`, outside the pool), opened at its first subscription, and
gives each event to the subscribers of its topic. A topic is forgotten
with its last subscriber. When the connection is lost, it is opened
again (after 1 second, then longer, 30 at most).

**A topic is its schema's.** A publication says the schema of the `Db`
it is sent through (`current_schema()`), and a subscription hears the
topic of its own schema: an application on one schema sees no
difference, and two tests at once, each on its schema
([Testing](testing.md)), do not hear each other's `project:1`.

- **An event is a nudge, not a record.** What is published while nobody
  listens (no subscriber yet, a connection being opened again) is lost:
  PostgreSQL keeps no notification. The state is in the database; an
  event says when to read it again. A page that opens its stream reads
  the current state first.
- **7,900 bytes of JSON** at most an event (PostgreSQL's notifications
  hold 8,000): publish a key and a few figures, not a document. Beyond,
  `publish` is an error that says so.
- **A subscriber too slow** to read (256 events behind) misses the
  oldest; the log says how many.
- **Each open stream holds a connection to the browser**, not to the
  database: the events come through the process's one listening
  connection.
- **In tests**, a test's transaction is never committed, so its events
  never leave: a test of events runs in a schema of its own,
  `#[zeste::test(schema)]` (`sample/tests/live.rs`).

## Not yet

- Events kept to be replayed: a reconnected `EventSource` gets what is
  published from then on; what it missed is the action's to send again
  ([Resuming](#resuming)), from the database.
- WebSockets (both ways): a browser that writes uses the API's actions.

## Coming from Django

| Django | zeste |
| --- | --- |
| Channels' groups (`group_send`), a Redis channel layer | `Events::publish` / `ctx.events`, through PostgreSQL |
| `django-eventstream`'s `send_event(channel, type, data)` | `ctx.publish(topic, &value)`; the type a variant of an enum of events (`#[derive(SseEvents)]`) |
| `django-eventstream`'s event ids and `Last-Event-ID` | `.ids(..)` and an argument `last: LastEventId` |
| a `StreamingHttpResponse` of `text/event-stream` | an action `#[action(GET, sse)]` answering `Sse<T>` |
| Channels' consumers, WebSockets | not in zeste |
