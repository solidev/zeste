// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_keys", include_str!("0002_keys.sql")),
        ("0003_user_email", include_str!("0003_user_email.sql")),
        ("0004_sign_in", include_str!("0004_sign_in.sql")),
    ],
    include_str!("0004_sign_in.state.json"),
)
