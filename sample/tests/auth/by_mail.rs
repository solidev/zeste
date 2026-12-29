//! What goes by mail: a password's reset and its codes, an address verified
//! (`verify_only`).

use super::*;

#[zeste::test(seed = "../../seed.sql")]
async fn reset_and_codes_by_mail(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let memory = Memory::new();
    let app = app(&memory, auth());
    let state = app.state(db.clone());

    // A reset: a mail with Django's token; always the same answer.
    let (status, body) = call(
        &app,
        &state,
        "POST",
        "/auth/pwreset",
        None,
        json!({ "username": "alice" }),
        None,
    )
    .await;
    assert_eq!((status, body), (200, json!({ "success": true })));
    let (_, body) = call(
        &app,
        &state,
        "POST",
        "/auth/pwreset",
        None,
        json!({ "username": "nobody" }),
        None,
    )
    .await;
    assert_eq!(body, json!({ "success": true }));
    let mails = memory.outbox();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, ["alice@railway.example"]);
    let token = mails[0]
        .text
        .split("token: ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    let (status, body) = call(
        &app,
        &state,
        "POST",
        "/auth/pwreset/process",
        None,
        json!({ "username": "alice", "token": token, "password": "short" }),
        None,
    )
    .await;
    assert_eq!(status, 400, "{body}");
    let (status, body) = call(
        &app,
        &state,
        "POST",
        "/auth/pwreset/process",
        None,
        json!({ "username": "alice", "token": token, "password": "a new password" }),
        None,
    )
    .await;
    assert_eq!((status, body), (200, json!({ "success": true })));
    // Used: the password changed, the token with it.
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/pwreset/process",
        None,
        json!({ "username": "alice", "token": token, "password": "another one" }),
        None,
    )
    .await;
    assert_eq!(status, 400);
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "alice", "password": "a new password" }),
        None,
    )
    .await;
    assert_eq!(status, 200);

    // A sign-in code.
    memory.clear();
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/code",
        None,
        json!({ "username": "bob" }),
        None,
    )
    .await;
    assert_eq!(status, 200);
    let mail = &memory.outbox()[0];
    assert_eq!(mail.to, ["bob@railway.example"]);
    let code = mail.subject.rsplit(' ').next().unwrap().to_owned();
    assert_eq!(code.len(), 6);
    assert!(mail.text.contains(&code));
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/code/token",
        None,
        json!({ "username": "bob", "code": "000000x" }),
        None,
    )
    .await;
    assert_eq!(status, 401);
    let (status, pair) = call(
        &app,
        &state,
        "POST",
        "/auth/code/token",
        None,
        json!({ "username": "bob", "code": code }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    assert!(pair["access"].is_string());
    // Once.
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/code/token",
        None,
        json!({ "username": "bob", "code": code }),
        None,
    )
    .await;
    assert_eq!(status, 401);
    // Twenty wrong codes sent at once are twenty attempts: the code is dead
    // after five, the right one is refused after them.
    let many = self::app(
        &memory,
        auth().attempts(100, std::time::Duration::from_secs(60)),
    );
    let many_state = many.state(db.clone());
    memory.clear();
    let (status, _) = call(
        &many,
        &many_state,
        "POST",
        "/auth/code",
        None,
        json!({ "username": "bob" }),
        None,
    )
    .await;
    assert_eq!(status, 200);
    let code = memory.outbox()[0]
        .subject
        .rsplit(' ')
        .next()
        .unwrap()
        .to_owned();
    let mut tries = tokio::task::JoinSet::new();
    for _ in 0..20 {
        let (app, state) = (many.clone(), many_state.clone());
        tries.spawn(async move {
            call(
                &app,
                &state,
                "POST",
                "/auth/code/token",
                None,
                json!({ "username": "bob", "code": "wrong" }),
                None,
            )
            .await
            .0
        });
    }
    assert!(tries.join_all().await.iter().all(|status| *status == 401));
    let (status, _) = call(
        &many,
        &many_state,
        "POST",
        "/auth/code/token",
        None,
        json!({ "username": "bob", "code": code }),
        None,
    )
    .await;
    assert_eq!(status, 401);
    // Limited as a password is: past the attempts of the window, 429.
    let few = self::app(
        &memory,
        auth().attempts(2, std::time::Duration::from_secs(60)),
    );
    let few_state = few.state(db.clone());
    let mut statuses = Vec::new();
    for _ in 0..3 {
        let (status, _) = call(
            &few,
            &few_state,
            "POST",
            "/auth/code/token",
            None,
            json!({ "username": "alice", "code": "wrong" }),
            None,
        )
        .await;
        statuses.push(status);
    }
    assert_eq!(statuses, [401, 401, 429]);
    // Its mail is the application's when it gives a template of that name.
    let app = sample::bare_app()
        .with(
            Mailer::new(memory.clone())
                .from("The railway <noreply@railway.example>")
                .template(
                    "auth_code",
                    "Code du réseau : {{ code }}",
                    "{{ code }}",
                    None,
                ),
        )
        .with(auth());
    let state = app.state(db.clone());
    memory.clear();
    call(
        &app,
        &state,
        "POST",
        "/auth/code",
        None,
        json!({ "username": "bob" }),
        None,
    )
    .await;
    assert!(memory.outbox()[0].subject.starts_with("Code du réseau : "));
    // Reactivation is off: no route.
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/activate",
        None,
        json!({ "username": "bob" }),
        None,
    )
    .await;
    assert_eq!(status, 404);
}

/// `verify_only`: the tokens another service issues (Django's, during a
/// move to zeste) sign in, and nothing is issued here.
#[zeste::test(seed = "../../seed.sql")]
async fn verify_only(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let memory = Memory::new();
    // The service that issues the tokens: the same secret.
    let issuer = app(&memory, auth());
    let issuer_state = issuer.state(db.clone());
    let (status, pair) = call(
        &issuer,
        &issuer_state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "alice", "password": "alice-password" }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    let access = pair["access"].as_str().unwrap().to_owned();

    // The application that only checks them.
    let checker = app(&memory, auth().verify_only());
    let state = checker.state(db.clone());
    let (status, mine) = call(
        &checker,
        &state,
        "GET",
        "/reservations",
        Some(&access),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 200, "{mine}");
    // No route to sign in: 404, and the refresh token is no access token.
    let (status, _) = call(
        &checker,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "alice", "password": "alice-password" }),
        None,
    )
    .await;
    assert_eq!(status, 404);
    let refresh = pair["refresh"].as_str().unwrap();
    let (status, _) = call(
        &checker,
        &state,
        "GET",
        "/reservations",
        Some(refresh),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 401);
    // And no table of its own in its migrations.
    let domains: Vec<&str> = checker
        .migrations()
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert!(!domains.contains(&"zeste_auth"), "{domains:?}");
}
