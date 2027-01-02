// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_add_library_article_tables", include_str!("0002_add_library_article_tables.sql")),
    ],
    include_str!("0002_add_library_article_tables.state.json"),
)
