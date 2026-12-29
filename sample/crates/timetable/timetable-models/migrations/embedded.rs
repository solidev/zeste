// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_time_and_interval", include_str!("0002_time_and_interval.sql")),
        ("0003_one_departure", include_str!("0003_one_departure.sql")),
    ],
    include_str!("0003_one_departure.state.json"),
)
