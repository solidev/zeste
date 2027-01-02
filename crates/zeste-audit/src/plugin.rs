//! The audit log in the application: its hook around the calls (what is
//! logged of a resource, the entry made after the answer: the client's
//! addresses, the body without its secrets) and its installation (the
//! option `audit`, the table's domain, the `audit-prune` command).

use std::net::IpAddr;
use std::time::Instant;

use jiff::Timestamp;
use serde_json::Value;

use super::{Audit, Entry, Level, Trusted, migrations, prune};
use zeste::api::params::RawParams as _;
use zeste::api::{Answer, Around, BoxFuture, Call, Next, Plugin, Setup};

impl Audit {
    /// What is logged of the call's resource: the application's setting,
    /// else the resource's option `audit`, else the default.
    fn level_of(&self, call: &Call<'_>) -> Level {
        if let Some((_, level)) = self
            .inner
            .levels
            .iter()
            .find(|(id, _)| *id == call.served.type_id())
        {
            return *level;
        }
        call.option("audit")
            .and_then(|value| value.as_str())
            .and_then(Level::parse)
            .unwrap_or(self.inner.default)
    }

    /// The client's addresses: `X-Forwarded-For`'s when the peer is a
    /// trusted proxy, then the peer's.
    fn ips(&self, call: &Call<'_>) -> Vec<String> {
        let peer = call.request.peer.map(|peer| peer.ip().to_canonical());
        // Its own proxies, or the application's when it was told none
        // (`Application::trusted_proxies`).
        let application = call
            .state
            .services
            .get::<zeste::api::throttle::TrustedProxies>();
        let trusted = match (&self.inner.trusted, peer) {
            (Trusted::All, _) => true,
            (Trusted::These(proxies), Some(peer)) => proxies.iter().any(|p| p.contains(&peer)),
            (Trusted::None, Some(peer)) => {
                application.is_some_and(|t| t.0.iter().any(|p| p.contains(&peer)))
            }
            _ => false,
        };
        let mut ips: Vec<String> = Vec::new();
        if trusted && let Some(forwarded) = call.header("x-forwarded-for") {
            ips.extend(
                forwarded
                    .split(',')
                    .map(str::trim)
                    .filter(|ip| ip.parse::<IpAddr>().is_ok())
                    .map(str::to_owned),
            );
        }
        if let Some(peer) = peer {
            ips.push(peer.to_string());
        }
        ips
    }

    /// The body as it is kept: without its secrets; its size only for what
    /// is not JSON or is over 16 KiB.
    fn kept_body(&self, call: &Call<'_>) -> Option<Value> {
        if call.request.body.is_empty() {
            return None;
        }
        let mut body: Value = match serde_json::from_slice(&call.request.body) {
            Ok(body) => body,
            // A form with files: its size, not its content.
            Err(_) => {
                return Some(serde_json::json!({ "not_json": call.request.body.len() }));
            }
        };
        strip(&mut body, &self.inner.secrets);
        let text = body.to_string();
        if text.len() > 16 * 1024 {
            return Some(serde_json::json!({ "truncated": text.len() }));
        }
        Some(body)
    }
}

/// Removes the secret fields, at any depth.
fn strip(value: &mut Value, secrets: &[String]) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !secrets.iter().any(|s| key.eq_ignore_ascii_case(s)));
            for value in map.values_mut() {
                strip(value, secrets);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| strip(v, secrets)),
        _ => {}
    }
}

/// The parameters as an object of lists.
fn params(query: &str) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in form_urlencoded_pairs(query) {
        // Only lists are inserted.
        if let Value::Array(values) = map.entry(key).or_insert_with(|| Value::Array(Vec::new())) {
            values.push(Value::String(value));
        }
    }
    Value::Object(map)
}

fn form_urlencoded_pairs(query: &str) -> Vec<(String, String)> {
    zeste::api::QueryParams::parse(query).pairs()
}

struct Hook(Audit);

impl Around for Hook {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            let level = self.0.level_of(call);
            let logged = match level {
                Level::Skip => false,
                Level::SkipReads => call.operation.writes(),
                Level::NoBody | Level::Body => true,
            };
            if !logged {
                return next.run(call).await;
            }
            let (timestamp, started) = (Timestamp::now(), Instant::now());
            let answer = next.run(call).await;
            let url = match call.request.query.is_empty() {
                true => call.request.path.clone(),
                false => format!("{}?{}", call.request.path, call.request.query),
            };
            let entry = Entry {
                timestamp,
                method: call.request.method.clone(),
                url,
                resource: call.path(),
                operation: call.operation.name(),
                object: call.id.map(str::to_owned),
                params: params(&call.request.query),
                status: answer.status,
                duration: started.elapsed(),
                // `zeste_audit.user_id` is a `bigint`: a UUID user is logged without
                // their key (zeste/TODO.md).
                user_id: call.user().and_then(|user| user.id.as_i64()),
                ips: self.0.ips(call),
                user_agent: call.header("user-agent").map(str::to_owned),
                referrer: call.header("referer").map(str::to_owned),
                data: match level {
                    Level::Body => self.0.kept_body(call),
                    _ => None,
                },
            };
            // A test's pinned database: written now, in the test's
            // transaction, rather than by a task on the same connection.
            match call.state.db.is_pinned() {
                true => self.0.write_now(&call.state.db, entry).await,
                false => self.0.send(&call.state.db, entry),
            }
            answer
        })
    }
}

impl Plugin for Audit {
    fn install(self, setup: &mut Setup<'_>) {
        setup.option(
            "audit",
            zeste::api::plugin::OptionKind::Str,
            "what the audit log keeps of the calls: skip, skip_reads, no_body or body",
        );
        if self.inner.own_table {
            setup.models(migrations()).command(
                "audit-prune",
                "delete the audit log's entries older than --days N (90 by default)",
                |cmd: zeste::api::CommandInput| async move {
                    let db = cmd.db()?;
                    let args = cmd.args.clone();

                    let days = match args.as_slice() {
                        [] => 90,
                        [flag, days] if flag == "--days" => days
                            .parse()
                            .map_err(|_| format!("not a number of days: {days}"))?,
                        _ => return Err("usage: audit-prune [--days N]".into()),
                    };
                    let deleted = prune(&db, days).await.map_err(|e| e.to_string())?;
                    println!("{deleted} entries deleted");
                    Ok(())
                },
            );
        }
        setup.service(self.clone()).around(Hook(self));
    }
}
