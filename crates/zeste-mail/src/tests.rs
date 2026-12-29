use super::*;
use serde_json::json;

#[tokio::test]
async fn a_memory_outbox_through_the_mailer() {
    let mailer = Mailer::shared(transport("memory:").unwrap());
    assert!(mailer.outbox().is_some_and(|sent| sent.is_empty()));
    assert!(Mailer::new(Console).outbox().is_none());
}

#[test]
fn templates_and_mime() {
    let mailer = Mailer::new(Memory::new())
        .template(
            "code",
            "Votre code {{ code }}\n",
            "Bonjour {{ user.name }},\nvotre code : {{ code }}",
            Some("<p>Bonjour {{ user.name }}, votre code : <b>{{ code }}</b></p>"),
        )
        .from("Zeste <noreply@example.org>");
    let context = json!({ "user": { "name": "<Ana>" }, "code": "123456" });
    let rendered = mailer.render("code", &context).unwrap();
    assert_eq!(rendered.subject, "Votre code 123456");
    assert!(rendered.text.contains("Bonjour <Ana>"));
    // The HTML is escaped, the text is not.
    assert!(rendered.html.unwrap().contains("Bonjour &lt;Ana&gt;"));
    assert!(mailer.render("nope", &context).is_err());

    let message = mailer
        .message("code", &context)
        .unwrap()
        .from("Zeste <noreply@example.org>")
        .to("ana@example.org")
        .header("X-Campaign", "spring")
        .attach("a.txt", "text/plain", b"hello".to_vec());
    let mime = String::from_utf8(message.mime().unwrap().formatted()).unwrap();
    assert!(mime.contains("Subject: Votre code 123456"));
    assert!(mime.contains("X-Campaign: spring"));
    assert!(mime.contains("multipart/alternative"));
    assert!(mime.contains("filename=\"a.txt\""));
    assert!(
        Message::new()
            .to("not an address")
            .from("a@b.c")
            .mime()
            .is_err()
    );
}
