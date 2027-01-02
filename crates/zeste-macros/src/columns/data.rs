//! The columns as the model's macro hands them over (`model/emit/columns.rs`
//! writes them):
//!
//! ```text
//! [model(Brand) table("catalog_brand") manual_key?]
//! [{ code (String) nullable? pk? key? fk(producer)? max_length(100)? format("email")? text?
//!    blank_default? file? time? binary? db_default? default? generated? read? unique? portable?
//!    doc("…")? } …]
//! [unique("a", "b") …]
//! ```

use proc_macro2::TokenStream;
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::{Ident, LitInt, LitStr, Result, Token, bracketed, parenthesized};

/// What the model says of itself and its columns.
pub(super) struct ModelColumns {
    /// The model's name, as its struct is named.
    pub(super) name: Ident,
    /// `#[model(manual_key)]`: its inserts give the key.
    pub(super) manual_key: bool,
    pub(super) columns: Vec<ColumnData>,
    /// Its unique sets without a condition, by column.
    pub(super) uniques: Vec<Vec<String>>,
}

/// One column.
#[derive(Default)]
pub(super) struct ColumnData {
    /// The model's field, raw prefix kept (`r#type`).
    pub(super) field: Option<Ident>,
    /// Its type without the `Option`, as the model writes it.
    pub(super) ty: TokenStream,
    pub(super) nullable: bool,
    /// The model's key.
    pub(super) pk: bool,
    /// A key: the model's, or a foreign key.
    pub(super) key: bool,
    /// The relation a foreign key gives (`producer` for `producer_id`).
    pub(super) fk: Option<Ident>,
    pub(super) max_length: Option<LitInt>,
    /// What its text or number is (`email`).
    pub(super) format: Option<LitStr>,
    /// A `String`.
    pub(super) text: bool,
    /// Its default is an empty text (`db_default = "''"`,
    /// `default = String::new()`).
    pub(super) blank_default: bool,
    /// A stored file (`zeste::db::types::File`): an input reads an upload.
    pub(super) file: bool,
    /// A `Timestamp`.
    pub(super) time: bool,
    /// A binary column (`zeste::db::types::Bytes`): an input from the
    /// model leaves it out unless named (Django's `BinaryField` is not
    /// editable).
    pub(super) binary: bool,
    /// `db_default = "…"`: the database fills it.
    pub(super) db_default: bool,
    /// `default = …`: a Rust value, `<Model>::__zeste_default_<name>()`.
    pub(super) default: bool,
    pub(super) generated: bool,
    /// Read through SQL (`read = "…"`).
    pub(super) read: bool,
    pub(super) unique: bool,
    /// Its type is written the same in any crate.
    pub(super) portable: bool,
    pub(super) doc: Option<LitStr>,
}

impl ColumnData {
    /// The model's field.
    pub(super) fn field(&self) -> &Ident {
        self.field.as_ref().expect("read with the column")
    }

    /// The column's name: the field without `r#`.
    pub(super) fn name(&self) -> String {
        self.field().unraw().to_string()
    }

    /// Its name as sent: a key by its relation's, unless `keys = columns`.
    pub(super) fn sent(&self, keys_as_columns: bool) -> String {
        match (&self.fk, keys_as_columns) {
            (Some(relation), false) => relation.unraw().to_string(),
            _ => self.name(),
        }
    }
}

impl Parse for ModelColumns {
    fn parse(input: ParseStream) -> Result<Self> {
        let header;
        bracketed!(header in input);
        let (mut name, mut manual_key) = (None, false);
        while !header.is_empty() {
            let key: Ident = header.parse()?;
            match key.to_string().as_str() {
                "model" => name = Some(parenthesized_ident(&header)?),
                "table" => drop(parenthesized_tokens(&header)?),
                _ => manual_key = true,
            }
        }
        let columns;
        bracketed!(columns in input);
        let mut list = Vec::new();
        while !columns.is_empty() {
            list.push(columns.parse()?);
        }
        let uniques;
        bracketed!(uniques in input);
        let mut sets = Vec::new();
        while !uniques.is_empty() {
            uniques.parse::<Ident>()?;
            let names;
            parenthesized!(names in uniques);
            let names = names.parse_terminated(<LitStr as Parse>::parse, Token![,])?;
            sets.push(names.iter().map(LitStr::value).collect());
        }
        Ok(ModelColumns {
            name: name.expect("the model's macro names it"),
            manual_key,
            columns: list,
            uniques: sets,
        })
    }
}

impl Parse for ColumnData {
    fn parse(input: ParseStream) -> Result<Self> {
        let content;
        syn::braced!(content in input);
        let mut column = ColumnData {
            field: Some(content.call(Ident::parse_any)?),
            ty: parenthesized_tokens(&content)?,
            ..ColumnData::default()
        };
        while !content.is_empty() {
            column.flag(&content)?;
        }
        Ok(column)
    }
}

impl ColumnData {
    /// One flag after the type.
    fn flag(&mut self, input: ParseStream) -> Result<()> {
        let key: Ident = input.parse()?;
        match key.to_string().as_str() {
            "nullable" => self.nullable = true,
            "pk" => self.pk = true,
            "key" => self.key = true,
            "fk" => self.fk = Some(parenthesized_ident(input)?),
            "max_length" => {
                let content;
                parenthesized!(content in input);
                self.max_length = Some(content.parse()?);
            }
            "format" => {
                let content;
                parenthesized!(content in input);
                self.format = Some(content.parse()?);
            }
            "text" => self.text = true,
            "blank_default" => self.blank_default = true,
            "file" => self.file = true,
            "time" => self.time = true,
            "binary" => self.binary = true,
            "db_default" => self.db_default = true,
            "default" => self.default = true,
            "generated" => self.generated = true,
            "read" => self.read = true,
            "unique" => self.unique = true,
            "portable" => self.portable = true,
            "doc" => {
                let content;
                parenthesized!(content in input);
                self.doc = Some(content.parse()?);
            }
            _ => return Err(syn::Error::new(key.span(), "unknown flag of a column")),
        }
        Ok(())
    }
}

/// `(name)`.
fn parenthesized_ident(input: ParseStream) -> Result<Ident> {
    let content;
    parenthesized!(content in input);
    content.call(Ident::parse_any)
}

/// `(tokens)`.
fn parenthesized_tokens(input: ParseStream) -> Result<TokenStream> {
    let content;
    parenthesized!(content in input);
    content.parse()
}
