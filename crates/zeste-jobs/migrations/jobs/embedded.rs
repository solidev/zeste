// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_dedupe_limit", include_str!("0002_dedupe_limit.sql")),
        ("0003_cancel", include_str!("0003_cancel.sql")),
    ],
    include_str!("0003_cancel.state.json"),
)
