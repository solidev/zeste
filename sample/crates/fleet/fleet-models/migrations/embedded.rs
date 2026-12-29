// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_extension_unaccent", include_str!("0002_extension_unaccent.sql")),
        ("0003_driver_grade", include_str!("0003_driver_grade.sql")),
    ],
    include_str!("0003_driver_grade.state.json"),
)
