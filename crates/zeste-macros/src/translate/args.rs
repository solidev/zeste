//! `tr!`'s arguments: the language, then `[ctx = ".."]`, then a text (and
//! its plural) or `id = ".."`, then the values, `name = expression`.

use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, LitStr, Token};

use super::message::{Key, Message, Value, checked_id};

/// A call of `tr!`.
pub struct Call {
    /// What says the language.
    pub lang: Expr,
    /// The message.
    pub message: Message,
}

const SHAPE: &str = "`tr!` takes the language, then the text: `tr!(lang, \"Ingredients\")`, \
                     `tr!(lang, \"Hello {name}\", name = user.name)`, `tr!(lang, id = \"home.intro\")`";

impl Parse for Call {
    fn parse(input: ParseStream) -> syn::Result<Call> {
        let span = input.span();
        if input.is_empty() {
            return Err(input.error(SHAPE));
        }
        let lang: Expr = input.parse()?;
        if !input.peek(Token![,]) {
            return Err(input.error(SHAPE));
        }
        input.parse::<Token![,]>()?;
        let context = keyed(input, "ctx")?;
        let key = key(input)?;
        let values = values(input)?;
        Ok(Call {
            lang,
            message: Message {
                context,
                key,
                values,
                span,
                count: None,
                fields: false,
            },
        })
    }
}

/// `name = ".."` when the input starts with it.
fn keyed(input: ParseStream, name: &str) -> syn::Result<Option<LitStr>> {
    let fork = input.fork();
    let named = fork.parse::<Ident>().is_ok_and(|i| i == name) && fork.peek(Token![=]);
    if !named {
        return Ok(None);
    }
    input.parse::<Ident>()?;
    input.parse::<Token![=]>()?;
    let text: LitStr = input
        .parse()
        .map_err(|e| syn::Error::new(e.span(), format!("`{name} = \"…\"` takes a string")))?;
    comma(input)?;
    Ok(Some(text))
}

/// The text and its plural, or the id.
fn key(input: ParseStream) -> syn::Result<Key> {
    if let Some(id) = keyed(input, "id")? {
        if input.peek(LitStr) {
            return Err(input.error(
                "an id has no second text: a counted id is `tr!(lang, id = \"…\", n = count)`",
            ));
        }
        return Ok(Key::Id(checked_id(id)?));
    }
    if !input.peek(LitStr) {
        return Err(input.error(SHAPE));
    }
    let singular: LitStr = input.parse()?;
    comma(input)?;
    let plural = match input.peek(LitStr) {
        true => {
            let plural: LitStr = input.parse()?;
            comma(input)?;
            Some(plural)
        }
        false => None,
    };
    Ok(Key::Text { singular, plural })
}

/// The values: `name = expression`, each once.
fn values(input: ParseStream) -> syn::Result<Vec<Value>> {
    let mut values: Vec<Value> = Vec::new();
    while !input.is_empty() {
        let shaped = input.peek(Ident) && input.peek2(Token![=]);
        if !shaped {
            return Err(input
                .error("a value is `name = expression`, named as the text names it (`{name}`)"));
        }
        let name: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        let expr: Expr = input.parse()?;
        if values.iter().any(|v| v.name == name) {
            return Err(syn::Error::new(
                name.span(),
                format!("the value `{name}` is given twice"),
            ));
        }
        values.push(Value {
            name,
            expr: quote::quote!(#expr),
        });
        comma(input)?;
    }
    Ok(values)
}

/// A comma, unless the input ends.
fn comma(input: ParseStream) -> syn::Result<()> {
    if !input.is_empty() {
        input.parse::<Token![,]>()?;
    }
    Ok(())
}
