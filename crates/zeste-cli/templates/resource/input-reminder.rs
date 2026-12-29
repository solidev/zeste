    // zeste: syntax reminder, delete when done ------------------------
    // the model gives types, lengths, keys (`fk`), defaults, unique sets;
    // what it does not say is written on a column's field, `_` its type:
    // #[input(min = 0, max = 50)]                pub seats: _,
    // #[input(choices("open", "closed"))]        pub status: _,
    // #[input(skip, optional)]                   pub reason: Option<String>,   for a hook
    // on the attribute: fields(name, other), exclude(created), validate = f
    // -----------------------------------------------------------------
