//! A client's dates through the API: read in one format each, a 400 that
//! says it otherwise, in the request's language. In a JSON body, a form
//! and a filter.

use serde_json::{Value, json};
use zeste::prelude::*;
use zeste::testing::{Client, Multipart, Response, Test};

const STAFF: &str = "staff-token";

/// The languages of the workspace, French the master: a request without
/// one is answered in French.
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Spoken {
    Fr,
    En,
    Es,
}

/// The railway in these languages.
fn client(db: &Db) -> Client {
    Client::new(&sample::bare_app().languages::<Spoken>(), db)
}

fn body(answer: Response, status: u16) -> Value {
    assert_eq!(answer.status(), status, "{}", answer.text());
    serde_json::from_slice(answer.bytes()).unwrap()
}

#[zeste::test(seed = "../../seed.sql")]
async fn a_json_body_s_dates(t: Test) {
    let c = client(&t.db);
    let sent = async |lang: &str, value: Value| {
        let request = c.patch("/stations/1").token(STAFF);
        request.header("accept-language", lang).json(&value).await
    };
    let fine = json!({ "opened": "1846-06-14", "opens_at": "05:30" });
    let station = body(sent("en", fine).await, 200);
    assert_eq!(station["opened"], json!("1846-06-14"));
    assert_eq!(station["opens_at"], json!("05:30:00"));
    // Each of these, jiff reads.
    let guessed = json!({ "opened": "1846-06-14T05:30:00", "opens_at": "05" });
    assert_eq!(
        body(sent("en", guessed.clone()).await, 400),
        json!({
            "opened": ["Expected a date as YYYY-MM-DD."],
            "opens_at": ["Expected a time as HH:MM or HH:MM:SS."],
        })
    );
    assert_eq!(
        body(sent("fr", guessed).await, 400),
        json!({
            "opened": ["Une date est attendue, au format AAAA-MM-JJ."],
            "opens_at": ["Une heure est attendue, au format HH:MM ou HH:MM:SS."],
        })
    );
}

/// A moment without its offset, or with half of it.
#[zeste::test(seed = "../../seed.sql")]
async fn a_moment_has_its_offset(t: Test) {
    let c = client(&t.db);
    let moved = async |value: &Value| {
        let request = c.patch("/journeys/1").token(STAFF);
        request.header("accept-language", "en").json(value).await
    };
    for departs_at in ["2030-05-01T08:00:00", "2030-05-01T08:00:00+01"] {
        let value = json!({ "departs_at": departs_at });
        let answer = moved(&value).await;
        let said = "Expected a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00.";
        assert_eq!(body(answer, 400), json!({ "departs_at": [said] }));
    }
    let value = json!({ "departs_at": "2030-05-01T09:00+01:00" });
    let answer = moved(&value).await;
    assert_eq!(
        body(answer, 200)["departs_at"],
        json!("2030-05-01T08:00:00Z")
    );
}

#[zeste::test(seed = "../../seed.sql")]
async fn a_form_s_dates(t: Test) {
    let c = client(&t.db);
    let sent = async |lang: &str, opened: &str, opens_at: &str| {
        let form = Multipart::new()
            .text("opened", opened)
            .text("opens_at", opens_at);
        let request = c.patch("/stations/1").token(STAFF);
        request
            .header("accept-language", lang)
            .multipart(form)
            .await
    };
    // What `<input type="date">` and `<input type="time">` send.
    let station = body(sent("en", "1846-06-14", "05:30").await, 200);
    assert_eq!(station["opened"], json!("1846-06-14"));
    assert_eq!(station["opens_at"], json!("05:30:00"));
    assert_eq!(
        body(sent("en", "18460614", "5:30").await, 400),
        json!({
            "opened": ["Expected a date as YYYY-MM-DD."],
            "opens_at": ["Expected a time as HH:MM or HH:MM:SS."],
        })
    );
    let french = body(sent("fr", "14/06/1846", "05:30").await, 400);
    let said = "Une date est attendue, au format AAAA-MM-JJ.";
    assert_eq!(french, json!({ "opened": [said] }));
}

#[zeste::test(seed = "../../seed.sql")]
async fn a_filter_s_date(t: Test) {
    let c = client(&t.db);
    let list = async |lang: &str, day: &str| {
        let request = c.get(&format!("/journeys?day={day}"));
        request.header("accept-language", lang).await
    };
    let found = body(list("en", "2030-05-01").await, 200);
    assert_eq!(found["results"].as_array().unwrap().len(), 2);
    let said = "Expected a date as YYYY-MM-DD.";
    assert_eq!(
        body(list("en", "20300501").await, 400),
        json!({ "day": [said] })
    );
    let said = "Une date est attendue, au format AAAA-MM-JJ.";
    assert_eq!(
        body(list("fr", "2030-05-01T08:00:00").await, 400),
        json!({ "day": [said] })
    );
}
