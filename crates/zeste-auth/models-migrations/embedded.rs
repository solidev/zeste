// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_user_confirmed", include_str!("0002_user_confirmed.sql")),
    ],
    include_str!("0002_user_confirmed.state.json"),
)
