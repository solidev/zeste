//! [`Levels`]: an enum of permission levels, each bringing others
//! (`Admin` brings `Write`, which brings `Read`), closed by its derive
//! when the code compiles; [`LevelSet`], a set of them, closed under what
//! they bring.

use std::fmt;
use std::marker::PhantomData;

use crate::choices::TextChoices;

/// Permission levels: `#[derive(Levels)]` on a fieldless enum, with
/// `#[levels(chain)]` (each level brings the ones after it) or
/// `#[levels(implies(Admin => [Write], Write => [Read]))]`. Stored as
/// text, as an enum of choices is (`TextChoices`, which the derive
/// writes too).
pub trait Levels: TextChoices + Copy + Eq + fmt::Debug + Send + Sync + 'static {
    /// Every level, in the enum's order.
    const ALL: &'static [Self];
    /// What each level brings, itself included, closed (Django's
    /// `induced`): a bit per level of [`Levels::ALL`], by position.
    const BRINGS: &'static [u64];

    /// Its position in [`Levels::ALL`].
    fn position(self) -> usize;

    /// What this level brings, itself included.
    fn brings(self) -> LevelSet<Self> {
        LevelSet::from_bits(Self::BRINGS[self.position()])
    }

    /// The levels that bring this one, itself included (Django's
    /// `implied`): a grant of any of them gives it.
    fn granted_by(self) -> LevelSet<Self> {
        let bit = 1u64 << self.position();
        let bits = Self::BRINGS
            .iter()
            .enumerate()
            .filter(|(_, brings)| *brings & bit != 0)
            .fold(0, |all, (i, _)| all | (1u64 << i));
        LevelSet::from_bits(bits)
    }
}

/// A set of levels of `L`, closed under what they bring when it is made
/// from grants ([`LevelSet::of`], [`LevelSet::grant`]). In JSON, the
/// levels' values in small letters, in the enum's order:
/// `["read", "storage", "write"]`.
pub struct LevelSet<L> {
    bits: u64,
    _l: PhantomData<fn() -> L>,
}

impl<L: Levels> LevelSet<L> {
    /// No level.
    pub fn empty() -> Self {
        Self::from_bits(0)
    }

    /// Every level of `L`.
    pub fn all() -> Self {
        Self::from_bits(L::BRINGS.iter().fold(0, |all, b| all | b))
    }

    /// These levels alone, not what they bring: a set to compare with
    /// (an arrow of `inherits(..)`: any of these parent levels).
    pub fn only(levels: impl IntoIterator<Item = L>) -> Self {
        let bits = levels
            .into_iter()
            .fold(0, |all, l| all | (1u64 << l.position()));
        Self::from_bits(bits)
    }

    /// What a grant of `level` gives: it and what it brings.
    pub fn of(level: L) -> Self {
        level.brings()
    }

    /// Adds a grant of `level`: it and what it brings.
    pub fn grant(&mut self, level: L) {
        self.bits |= L::BRINGS[level.position()];
    }

    /// Is `level` in the set?
    pub fn contains(&self, level: L) -> bool {
        self.bits & (1u64 << level.position()) != 0
    }

    /// No level at all?
    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// The levels, in the enum's order.
    pub fn iter(&self) -> impl Iterator<Item = L> + '_ {
        L::ALL.iter().copied().filter(|level| self.contains(*level))
    }

    /// Both sets' levels.
    pub fn union(self, other: Self) -> Self {
        Self::from_bits(self.bits | other.bits)
    }

    /// The levels both sets have.
    pub fn intersection(self, other: Self) -> Self {
        Self::from_bits(self.bits & other.bits)
    }
}

impl<L> LevelSet<L> {
    pub(crate) fn from_bits(bits: u64) -> Self {
        LevelSet {
            bits,
            _l: PhantomData,
        }
    }
}

// By hand: derives would ask `L` for what the set does not hold.
impl<L> Clone for LevelSet<L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for LevelSet<L> {}

impl<L> PartialEq for LevelSet<L> {
    fn eq(&self, other: &Self) -> bool {
        self.bits == other.bits
    }
}

impl<L> Eq for LevelSet<L> {}

impl<L: Levels> Default for LevelSet<L> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<L: Levels> fmt::Debug for LevelSet<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<L: Levels> FromIterator<L> for LevelSet<L> {
    /// The levels granted, each with what it brings.
    fn from_iter<I: IntoIterator<Item = L>>(levels: I) -> Self {
        let mut set = Self::empty();
        levels.into_iter().for_each(|level| set.grant(level));
        set
    }
}

/// The levels' values in small letters, in the enum's order.
impl<L: Levels> serde::Serialize for LevelSet<L> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter().map(|level| level.value().to_lowercase()))
    }
}

/// Read back from its list of names, as it is sent (small letters; the
/// stored values, in capitals, are read too): a client, or a test's typed
/// answer. A name that is no level is an error.
impl<'de, L: Levels> serde::Deserialize<'de> for LevelSet<L> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let names = Vec::<String>::deserialize(deserializer)?;
        let mut out = LevelSet::empty();
        for name in names {
            let level = L::ALL
                .iter()
                .copied()
                .find(|l| l.value().eq_ignore_ascii_case(&name))
                .ok_or_else(|| serde::de::Error::custom(format!("`{name}` is no level")))?;
            out.grant(level);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
