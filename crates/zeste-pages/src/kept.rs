//! A page kept ([`Page::cached`](super::Page::cached)): its
//! `Cache-Control`, its `ETag` and 304; with the cache plugin, its HTML in
//! the store under the path, the parameters a page reads, who shares it
//! ([`Page::by`](super::Page::by)), with the tables it read (recorded,
//! and those of [`Page::reads`](super::Page::reads)) and their
//! generations.

use super::call::PageCall;
use super::lang::SiteLanguage;
use super::page::Page;
use zeste::api::Answer;

/// Parameters of tracking: not a page's, not in its key.
#[cfg(feature = "cache")]
const TRACKING: [&str; 5] = ["fbclid", "gclid", "msclkid", "mc_cid", "mc_eid"];

/// A page's answer finished: its `Cache-Control` by what it says of its
/// caching (an error is never kept); a kept page's `ETag`, and a 304 when
/// the client has it.
pub(super) fn finish<L: SiteLanguage>(
    page: &Page<L>,
    request: &zeste::api::Request,
    mut answer: Answer,
) -> Answer {
    let control = match (page.personal, page.cached, answer.status) {
        (true, _, _) => "private, no-store".to_owned(),
        // Kept per user, per groups: the browser's only.
        (false, Some(_), 200) if !page.for_everyone() => "private, no-cache".to_owned(),
        (false, Some(ttl), 200) => {
            let ttl = ttl.as_secs();
            format!("public, max-age=0, s-maxage={ttl}, stale-while-revalidate={ttl}")
        }
        _ => "no-cache".to_owned(),
    };
    if answer.header("cache-control").is_none() {
        answer.set_header("cache-control", control);
    }
    match page.cached {
        Some(_) => tagged(request, answer),
        None => answer,
    }
}

/// A kept page's answer: its `ETag`, a 304 when the client has it.
pub(super) fn tagged(request: &zeste::api::Request, mut answer: Answer) -> Answer {
    if answer.status != 200 {
        return answer;
    }
    let etag = format!("\"{}\"", hash(&answer.body));
    answer.set_header("etag", &etag);
    let has = request
        .header("if-none-match")
        .is_some_and(|tags| tags.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
    if has {
        answer.status = 304;
        answer.body.clear();
    }
    answer
}

#[cfg(feature = "cache")]
/// The key of a page in the store: its path, its parameters but those of
/// tracking (sorted), who shares it (`by`). The tables it read are in the
/// entry (`entry.rs`).
pub(super) fn key<L: SiteLanguage>(call: &PageCall<L>, by: &zeste_cache::By) -> String {
    let mut params: Vec<(String, String)> = form_urlencoded_pairs(&call.request.query)
        .into_iter()
        .filter(|(name, _)| !name.starts_with("utm_") && !TRACKING.contains(&name.as_str()))
        .collect();
    params.sort();
    let who = by.part(&call.ctx);
    let text = format!("{}?{params:?}|{who}", call.request.path);
    format!("page:{}:{}", call.request.path, hash(text.as_bytes()))
}

#[cfg(feature = "cache")]
fn form_urlencoded_pairs(query: &str) -> Vec<(String, String)> {
    use zeste::api::params::RawParams as _;
    zeste::api::QueryParams::parse(query).pairs()
}

/// FNV-1a twice, with two offsets: 32 hex digits, the same in every
/// process and every version (as the cache's `ETag`s).
fn hash(bytes: &[u8]) -> String {
    let fnv = |mut h: u64| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    };
    format!(
        "{:016x}{:016x}",
        fnv(0xcbf2_9ce4_8422_2325),
        fnv(0x6c62_272e_07bb_0142)
    )
}

/// The page's answer from the store, or made and kept there: with the
/// cache plugin, a page that says [`Page::cached`](super::Page::cached).
#[cfg(feature = "cache")]
pub(super) async fn through_store<L, F, Fut>(page: &Page<L>, call: PageCall<L>, make: F) -> Answer
where
    L: SiteLanguage,
    F: FnOnce(PageCall<L>) -> Fut,
    Fut: std::future::Future<Output = Answer>,
{
    let (Some(ttl), Some(cache)) = (
        page.cached,
        call.ctx.service::<zeste_cache::Cache>().cloned(),
    ) else {
        return make(call).await;
    };
    use super::entry::Got;
    let key = key(&call, &page.by);
    let more: Vec<String> = page.reads.iter().map(|t| (*t).to_owned()).collect();
    match super::entry::through(&cache, &key, ttl, &more, || make(call)).await {
        Got::Kept(body) => {
            let mut answer = Answer::new(200);
            answer.set_header("content-type", "text/html; charset=utf-8");
            answer.set_header("x-zeste-cache", "hit");
            answer.body = body;
            answer
        }
        Got::Made(mut answer) => {
            if answer.status == 200 {
                answer.set_header("x-zeste-cache", "miss");
            }
            answer
        }
    }
}

/// A page's answer may be kept when it is a 200 with its body.
#[cfg(feature = "cache")]
impl super::entry::Keepable for Answer {
    fn body(&self) -> Option<Vec<u8>> {
        (self.status == 200 && !self.is_streamed()).then(|| self.body.clone())
    }
}

#[cfg(not(feature = "cache"))]
pub(super) async fn through_store<L, F, Fut>(_page: &Page<L>, call: PageCall<L>, make: F) -> Answer
where
    L: SiteLanguage,
    F: FnOnce(PageCall<L>) -> Fut,
    Fut: std::future::Future<Output = Answer>,
{
    make(call).await
}
