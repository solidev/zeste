// The migrations of this folder, for the binary: written by `make`, not by hand.
(
    &[
        ("0001_initial", include_str!("0001_initial.sql")),
        ("0002_keys", include_str!("0002_keys.sql")),
        ("0003_station_photo", include_str!("0003_station_photo.sql")),
        ("0004_lines", include_str!("0004_lines.sql")),
        ("0005_line_images", include_str!("0005_line_images.sql")),
        ("0006_geography", include_str!("0006_geography.sql")),
        ("0007_extension_unaccent", include_str!("0007_extension_unaccent.sql")),
        ("0008_keys_of_other_types", include_str!("0008_keys_of_other_types.sql")),
        ("0009_time_and_interval", include_str!("0009_time_and_interval.sql")),
        ("0010_folded", include_str!("0010_folded.sql")),
        ("0011_station_facilities", include_str!("0011_station_facilities.sql")),
        ("0012_trigram", include_str!("0012_trigram.sql")),
        ("0013_line_grants", include_str!("0013_line_grants.sql")),
        ("0014_vector", include_str!("0014_vector.sql")),
        ("0015_region_grants", include_str!("0015_region_grants.sql")),
        ("0016_spatial_indexes", include_str!("0016_spatial_indexes.sql")),
        ("0017_region_stats", include_str!("0017_region_stats.sql")),
    ],
    include_str!("0017_region_stats.state.json"),
)
