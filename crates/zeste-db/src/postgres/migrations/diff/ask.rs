//! [`Ask`]: whether something that disappeared and something that appeared
//! are one thing renamed, which only whoever changed the models knows.
//!
//! `zeste make` asks on the terminal; [`Renames`] are the answers given
//! beforehand, and [`NoRename`] says no to everything.

/// What only whoever changed the models knows: whether something that
/// disappeared and something that appeared are the same thing under a new
/// name. Asked when a migration is made, as Django does.
pub trait Ask {
    /// Whether the table `from`, gone, is `to`, new, renamed.
    fn renamed_table(&mut self, from: &str, to: &str) -> bool;
    /// Whether the column `from` of `table`, gone, is `to`, new, renamed.
    fn renamed_column(&mut self, table: &str, from: &str, to: &str) -> bool;
    /// Whether the label `from` of the enumerated type `name`, gone, is
    /// `to`, new, renamed. No, unless told.
    fn renamed_value(&mut self, _name: &str, _from: &str, _to: &str) -> bool {
        false
    }
    /// The renames given beforehand that nothing asked about: `make`
    /// refuses them before it writes, a rename missed being a column
    /// dropped with its data.
    fn unused(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Nothing was renamed: what disappeared is dropped, what appeared is new.
pub struct NoRename;

impl Ask for NoRename {
    fn renamed_table(&mut self, _: &str, _: &str) -> bool {
        false
    }
    fn renamed_column(&mut self, _: &str, _: &str, _: &str) -> bool {
        false
    }
}

/// The renames given beforehand: `old_table=new_table`,
/// `table.old_column=new_column` (the table under its new name), and
/// `type.old_label=new_label` for an enumerated type.
pub struct Renames(pub Vec<String>);

impl Ask for Renames {
    fn renamed_table(&mut self, from: &str, to: &str) -> bool {
        self.0.contains(&format!("{from}={to}"))
    }
    fn renamed_column(&mut self, table: &str, from: &str, to: &str) -> bool {
        self.0.contains(&format!("{table}.{from}={to}"))
    }
    fn renamed_value(&mut self, name: &str, from: &str, to: &str) -> bool {
        self.0.contains(&format!("{name}.{from}={to}"))
    }
}
