//! A set of levels, by a levels enum written as its derive writes it.

use super::{LevelSet, Levels};
use crate::choices::TextChoices;

/// A tariff's levels: `Region` and `Storage` side by side under `Write`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tarif {
    Admin,
    Write,
    Region,
    Storage,
    Read,
}

impl TextChoices for Tarif {
    const CHOICES: &'static [(&'static str, &'static str)] = &[
        ("ADMIN", "Admin"),
        ("WRITE", "Write"),
        ("REGION", "Region"),
        ("STORAGE", "Storage"),
        ("READ", "Read"),
    ];
    const OPEN: bool = false;

    fn value(&self) -> &str {
        Self::CHOICES[self.position()].0
    }

    fn choice(value: &str) -> Option<Self> {
        let i = Self::CHOICES.iter().position(|(v, _)| *v == value)?;
        Some(Self::ALL[i])
    }

    fn from_value(value: &str) -> Option<Self> {
        Self::choice(value)
    }
}

impl Levels for Tarif {
    const ALL: &'static [Self] = &[
        Tarif::Admin,
        Tarif::Write,
        Tarif::Region,
        Tarif::Storage,
        Tarif::Read,
    ];
    // Admin brings all; Write brings Region, Storage, Read; each of those
    // brings Read.
    const BRINGS: &'static [u64] = &[0b11111, 0b11110, 0b10100, 0b11000, 0b10000];

    fn position(self) -> usize {
        self as usize
    }
}

#[test]
fn what_a_level_brings_and_what_grants_it() {
    let write = LevelSet::of(Tarif::Write);
    assert_eq!(
        write.iter().collect::<Vec<_>>(),
        [Tarif::Write, Tarif::Region, Tarif::Storage, Tarif::Read]
    );
    assert!(!write.contains(Tarif::Admin));
    assert_eq!(
        Tarif::Region.granted_by().iter().collect::<Vec<_>>(),
        [Tarif::Admin, Tarif::Write, Tarif::Region]
    );
    let two: LevelSet<Tarif> = [Tarif::Region, Tarif::Storage].into_iter().collect();
    assert_eq!(
        serde_json::to_value(two).unwrap(),
        serde_json::json!(["region", "storage", "read"])
    );
    assert_eq!(LevelSet::<Tarif>::all(), LevelSet::of(Tarif::Admin));
    assert!(LevelSet::<Tarif>::empty().is_empty());
}
