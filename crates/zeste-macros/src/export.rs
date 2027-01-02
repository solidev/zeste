//! `#[derive(Export)]`: an export serializer, written from the output it
//! exports. See `zeste_api::export`.
//!
//! [`expand`] reads `#[export(..)]` ([`ExportArgs`]) and each field, a
//! `#[column(..)]` or `#[columns(..)]` ([`Part`]); `emit.rs` writes the
//! `impl Export` and the checks of the fields it reads.

mod emit;

use proc_macro2::TokenStream;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Ident, LitFloat, LitInt, LitStr, Result, Token};

/// `#[derive(Export)]`: the attribute and the fields read, then the export
/// written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let args = ExportArgs::parse(&input)?;
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(Error::new(name.span(), "an export is a struct"));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(name.span(), "an export has named fields"));
    };
    let parts = fields
        .named
        .iter()
        .map(Part::parse)
        .collect::<Result<Vec<_>>>()?;
    Ok(emit::all(name, &args, &parts))
}

/// `#[export(of = …Out, name, sheet, style, header_style)]`.
struct ExportArgs {
    /// The serializer's output it exports.
    of: syn::Type,
    /// The file's name; the struct's by default.
    name: Option<LitStr>,
    /// The sheet's name; the struct's by default.
    sheet: Option<LitStr>,
    /// The cells' style, and the headers', unless a column gives its own.
    style: Option<LitStr>,
    header_style: Option<LitStr>,
}

/// `#[column(..)]` or `#[columns(..)]` on a field.
#[derive(Default)]
struct ColumnArgs {
    label: Option<LitStr>,
    key: Option<LitStr>,
    /// `from = a.b.c`: the output's field it reads, by its path.
    from: Vec<String>,
    /// `with = function`: what makes its cell (its cells, for `columns`).
    with: Option<syn::Path>,
    width: Option<f64>,
    style: Option<LitStr>,
    header_style: Option<LitStr>,
    /// The output's fields it reads, checked to be there.
    needs: Vec<String>,
}

/// A field of the export: one column, or several made by a function.
enum Part {
    /// `#[column(..)]` on the field `ident`.
    Column { ident: Ident, c: ColumnArgs },
    /// `#[columns(with = …)]`.
    Columns { with: syn::Path, c: ColumnArgs },
}

impl ExportArgs {
    /// The struct's `#[export(..)]`, which must say what it exports.
    fn parse(input: &DeriveInput) -> Result<Self> {
        let name = &input.ident;
        let attr = input
            .attrs
            .iter()
            .find(|a| a.path().is_ident("export"))
            .ok_or_else(|| {
                Error::new(
                    name.span(),
                    "an export says what it exports: #[export(of = …Out)]",
                )
            })?;
        let (mut of, mut export_name, mut sheet, mut style, mut header_style) =
            (None, None, None, None, None);
        attr.parse_nested_meta(|meta| {
            let key = |n: &str| meta.path.is_ident(n);
            if key("of") {
                of = Some(meta.value()?.parse()?);
            } else if key("name") {
                export_name = Some(meta.value()?.parse()?);
            } else if key("sheet") {
                sheet = Some(meta.value()?.parse()?);
            } else if key("style") {
                style = Some(meta.value()?.parse()?);
            } else if key("header_style") {
                header_style = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("expected `of`, `name`, `sheet`, `style` or `header_style`"));
            }
            Ok(())
        })?;
        Ok(ExportArgs {
            of: of.ok_or_else(|| {
                Error::new(attr.span(), "an export says what it exports: `of = …Out`")
            })?,
            name: export_name,
            sheet,
            style,
            header_style,
        })
    }
}

impl Part {
    /// A field: its column, or its columns, which a function makes.
    fn parse(field: &syn::Field) -> Result<Self> {
        let ident = field.ident.as_ref().expect("named");
        let column = field.attrs.iter().find(|a| a.path().is_ident("column"));
        let columns = field.attrs.iter().find(|a| a.path().is_ident("columns"));
        match (column, columns) {
            (Some(attr), None) => {
                let c = parse_column(attr)?;
                if c.with.is_some() && !c.from.is_empty() {
                    return Err(Error::new(
                        attr.span(),
                        "a column is `from` a field or `with` a function, not both",
                    ));
                }
                Ok(Part::Column {
                    ident: ident.clone(),
                    c,
                })
            }
            (None, Some(attr)) => {
                let c = parse_column(attr)?;
                let with = c
                    .with
                    .clone()
                    .ok_or_else(|| Error::new(attr.span(), "columns are made `with` a function"))?;
                Ok(Part::Columns { with, c })
            }
            _ => Err(Error::new(
                ident.span(),
                "a field of an export is `#[column(..)]` or `#[columns(..)]`",
            )),
        }
    }
}

/// A width: `12` or `12.5`.
fn number(input: syn::parse::ParseStream) -> Result<f64> {
    if input.peek(LitFloat) {
        input.parse::<LitFloat>()?.base10_parse()
    } else {
        input.parse::<LitInt>()?.base10_parse()
    }
}

/// A field's `#[column(..)]` or `#[columns(..)]`.
fn parse_column(attr: &syn::Attribute) -> Result<ColumnArgs> {
    let mut args = ColumnArgs::default();
    attr.parse_nested_meta(|meta| {
        let key = |name: &str| meta.path.is_ident(name);
        if key("label") {
            args.label = Some(meta.value()?.parse()?);
        } else if key("key") {
            args.key = Some(meta.value()?.parse()?);
        } else if key("from") {
            let input = meta.value()?;
            let first: Ident = input.parse()?;
            args.from.push(first.to_string());
            while input.peek(Token![.]) {
                input.parse::<Token![.]>()?;
                let next: Ident = input.parse()?;
                args.from.push(next.to_string());
            }
        } else if key("with") {
            args.with = Some(meta.value()?.parse()?);
        } else if key("width") {
            args.width = Some(number(meta.value()?)?);
        } else if key("style") {
            args.style = Some(meta.value()?.parse()?);
        } else if key("header_style") {
            args.header_style = Some(meta.value()?.parse()?);
        } else if key("needs") {
            meta.parse_nested_meta(|field| {
                let ident = field.path.get_ident().ok_or_else(|| field.error("a field's name"))?;
                args.needs.push(ident.unraw().to_string());
                Ok(())
            })?;
        } else {
            return Err(meta.error(
                "expected `label`, `key`, `from`, `with`, `width`, `style`, `header_style` or `needs(..)`",
            ));
        }
        Ok(())
    })?;
    Ok(args)
}
