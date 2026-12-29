//! [`Redis`]: the cache's [`Store`] in Redis (feature `cache-redis`),
//! shared by the processes of an application; the throttle's counters too.
//!
//! A connection made on first use and again when it is lost, one attempt a
//! second at most: a Redis that is down answers at once as an empty store.

use std::time::Duration;

use redis::aio::ConnectionManager;
use tokio::sync::OnceCell;

use super::Store;
use zeste::api::BoxFuture;

/// A store in Redis: what several processes share. It connects on
/// first use, and again when the connection is lost. A connection
/// that fails is not tried again for a second: a Redis down answers
/// at once, as an empty store (and the throttle lets requests
/// through), rather than holding each request.
pub struct Redis {
    client: redis::Client,
    connection: OnceCell<ConnectionManager>,
    /// Until when a failed connection is not tried again.
    down_until: std::sync::Mutex<Option<std::time::Instant>>,
}

/// One attempt, a second at most: the store is a cache and counters,
/// not worth holding a request for.
fn config() -> redis::aio::ConnectionManagerConfig {
    redis::aio::ConnectionManagerConfig::new()
        .set_number_of_retries(0)
        .set_connection_timeout(Some(Duration::from_secs(1)))
        .set_response_timeout(Some(Duration::from_secs(1)))
}

impl Redis {
    /// `redis://host:port/db`.
    pub fn new(url: &str) -> Result<Redis, String> {
        Ok(Redis {
            client: redis::Client::open(url).map_err(|e| e.to_string())?,
            connection: OnceCell::new(),
            down_until: std::sync::Mutex::new(None),
        })
    }

    /// The connection, made on first use.
    async fn connect(&self) -> Result<ConnectionManager, redis::RedisError> {
        self.connection
            .get_or_try_init(|| ConnectionManager::new_with_config(self.client.clone(), config()))
            .await
            .cloned()
    }

    /// The connection; `None`, at once, within a second of a failed one.
    async fn connection(&self) -> Option<ConnectionManager> {
        use zeste::db::locks::Held as _;
        let now = std::time::Instant::now();
        if self.connection.get().is_none()
            && self.down_until.held().is_some_and(|until| until > now)
        {
            return None;
        }
        match self.connect().await {
            Ok(connection) => Some(connection),
            Err(error) => {
                *self.down_until.held() = Some(now + Duration::from_secs(1));
                tracing::warn!(target: "zeste::cache", %error, "Redis unreachable");
                None
            }
        }
    }

    /// Runs `command`; `None` (and a warning) when Redis fails.
    async fn run<T: redis::FromRedisValue>(&self, command: redis::Cmd) -> Option<T> {
        let mut connection = self.connection().await?;
        match command.query_async(&mut connection).await {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!(target: "zeste::cache", %error, "Redis command failed");
                None
            }
        }
    }
}

impl Store for Redis {
    fn check(&self) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async move {
            let mut connection = self.connect().await.map_err(|e| e.to_string())?;
            let pong: String = redis::cmd("PING")
                .query_async(&mut connection)
                .await
                .map_err(|e| e.to_string())?;
            Ok(Some(format!("Redis: {pong}")))
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            self.run::<Option<Vec<u8>>>(redis::cmd("GET").arg(key).clone())
                .await
                .flatten()
        })
    }

    fn set<'a>(&'a self, key: &'a str, value: Vec<u8>, ttl: Duration) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let ms = ttl.as_millis().max(1) as u64;
            self.run::<()>(
                redis::cmd("SET")
                    .arg(key)
                    .arg(value)
                    .arg("PX")
                    .arg(ms)
                    .clone(),
            )
            .await;
        })
    }

    fn remove<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.run::<()>(redis::cmd("DEL").arg(key).clone()).await;
        })
    }

    fn incr<'a>(&'a self, key: &'a str) -> BoxFuture<'a, i64> {
        Box::pin(async move {
            self.run::<i64>(redis::cmd("INCR").arg(key).clone())
                .await
                .unwrap_or(0)
        })
    }

    fn hit<'a>(
        &'a self,
        current: &'a str,
        previous: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<(u64, u64), String>> {
        Box::pin(async move {
            let mut connection = self
                .connection()
                .await
                .ok_or_else(|| "Redis unreachable".to_owned())?;
            // One round trip: INCR and EXPIRE of the current window,
            // GET of the previous one.
            let (raised, previous): (u64, Option<u64>) = redis::pipe()
                .cmd("INCR")
                .arg(current)
                .cmd("EXPIRE")
                .arg(current)
                .arg(ttl.as_secs().max(1))
                .ignore()
                .cmd("GET")
                .arg(previous)
                .query_async(&mut connection)
                .await
                .map_err(|e| e.to_string())?;
            Ok((raised, previous.unwrap_or(0)))
        })
    }

    fn take_back<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let mut connection = self
                .connection()
                .await
                .ok_or_else(|| "Redis unreachable".to_owned())?;
            redis::cmd("DECR")
                .arg(key)
                .query_async::<i64>(&mut connection)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    fn get_many<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Vec<Option<Vec<u8>>>> {
        Box::pin(async move {
            if keys.is_empty() {
                return Vec::new();
            }
            self.run::<Vec<Option<Vec<u8>>>>(redis::cmd("MGET").arg(keys).clone())
                .await
                .unwrap_or_else(|| vec![None; keys.len()])
        })
    }
}
