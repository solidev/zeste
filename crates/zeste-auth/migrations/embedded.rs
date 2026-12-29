// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_blacklist", include_str!("0002_blacklist.sql")),
        ("0003_email", include_str!("0003_email.sql")),
        ("0004_api_tokens", include_str!("0004_api_tokens.sql")),
        ("0005_token_scopes", include_str!("0005_token_scopes.sql")),
    ],
    include_str!("0005_token_scopes.state.json"),
)
