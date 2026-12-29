// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_api_tokens", include_str!("0002_api_tokens.sql")),
        ("0003_token_scopes", include_str!("0003_token_scopes.sql")),
    ],
    include_str!("0003_token_scopes.state.json"),
)
