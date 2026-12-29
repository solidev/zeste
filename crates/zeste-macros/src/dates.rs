//! The types of dates and times are jiff's, which the derives know by
//! their names; chrono's, which zeste had before, are refused with the name
//! to write instead: `DateTime<Utc>` is a `Timestamp`.

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, GenericArgument, PathArguments, PathSegment, Result, Type};

/// The fields of a struct of columns, of values sent or of parameters:
/// each one typed by chrono is an error, all told together.
pub fn refuse_chrono(input: &DeriveInput) -> Result<()> {
    let Data::Struct(data) = &input.data else {
        return Ok(());
    };
    let errors = data.fields.iter().filter_map(|f| chrono_type(&f.ty).err());
    match errors.reduce(|mut all, error| {
        all.combine(error);
        all
    }) {
        Some(all) => Err(all),
        None => Ok(()),
    }
}

/// An error when `ty` is a type of chrono's, or holds one (`Option<…>`,
/// `Vec<…>`).
pub fn chrono_type(ty: &Type) -> Result<()> {
    let Type::Path(path) = ty else { return Ok(()) };
    let Some(last) = path.path.segments.last() else {
        return Ok(());
    };
    let Some((name, whole)) = of_jiff(last) else {
        return arguments(last).try_for_each(chrono_type);
    };
    let written = last.to_token_stream().to_string().replace(' ', "");
    Err(Error::new(
        ty.span(),
        format!(
            "`{written}` is chrono's: zeste's dates and times are jiff's, write `{name}` \
             (zeste::db::jiff::{whole})"
        ),
    ))
}

/// jiff's type for one of chrono's, by its name: alone, and by its path in
/// jiff. jiff has a `DateTime` too, which takes no zone.
fn of_jiff(segment: &PathSegment) -> Option<(&'static str, &'static str)> {
    Some(match segment.ident.to_string().as_str() {
        "DateTime" if arguments(segment).next().is_some() => ("Timestamp", "Timestamp"),
        "NaiveDateTime" => ("DateTime", "civil::DateTime"),
        "NaiveDate" => ("Date", "civil::Date"),
        "NaiveTime" => ("Time", "civil::Time"),
        _ => return None,
    })
}

/// The types between a segment's angle brackets.
fn arguments(segment: &PathSegment) -> impl Iterator<Item = &Type> {
    let arguments = match &segment.arguments {
        PathArguments::AngleBracketed(arguments) => Some(&arguments.args),
        _ => None,
    };
    arguments.into_iter().flatten().filter_map(|a| match a {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}
