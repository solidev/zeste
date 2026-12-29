// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_book_status", include_str!("0002_book_status.sql")),
        ("0003_unaccent", include_str!("0003_unaccent.sql")),
    ],
    include_str!("0003_unaccent.state.json"),
)
