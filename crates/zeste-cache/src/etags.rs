//! [`ETags`]: the `ETag`, `Last-Modified` and 304 of the cache for every
//! list, retrieve and `cached` action, without keeping anything. A hook
//! after the handler; the headers are written as the cache's
//! (`cached.rs`).

use super::cached::{answered, hash, now_ms};
use zeste::api::{Answer, Around, BoxFuture, Call, Next, Plugin, Setup};

/// `ETag`, `Last-Modified` and 304 for every list, retrieve and `cached`
/// action, without keeping anything: the client is spared the transfer, the server still
/// does the work.
pub struct ETags;

struct ETagHook;

impl Around for ETagHook {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            let answer = next.run(call).await;
            // A streamed body is never held: no hash of it.
            if !call.operation.may_be_kept()
                || answer.status != 200
                || answer.is_streamed()
                || answer.header("etag").is_some()
                || call.export_format().is_some()
            {
                return answer;
            }
            let etag = format!("\"{}\"", hash(&answer.body));
            let headers = answer.headers.clone();
            let mut out = answered(call, 200, &etag, now_ms() / 1000, answer.body, "none");
            out.headers
                .retain(|(name, _)| name != "x-zeste-cache" && name != "last-modified");
            for (name, value) in headers {
                if out.header(&name).is_none() {
                    out.set_header(&name, value);
                }
            }
            out
        })
    }
}

impl Plugin for ETags {
    fn install(self, setup: &mut Setup<'_>) {
        setup.around(ETagHook);
    }
}
