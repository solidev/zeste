//! `#[zeste::test]`: a test given a database, the application and a client.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, Expr, ItemFn, LitStr, Result, ReturnType};

/// `#[zeste::test(schema, app = …, seed = "…", sql = "…")]`.
#[derive(Default)]
struct TestArgs {
    schema: bool,
    app: Option<Expr>,
    seed: Option<LitStr>,
    sql: Vec<LitStr>,
}

/// The attribute's keys.
fn parse_args(args: TokenStream) -> Result<TestArgs> {
    let mut out = TestArgs::default();
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("schema") {
            if !meta.input.is_empty() && !meta.input.peek(syn::Token![,]) {
                return Err(meta.error(
                    "`schema` takes no value: `#[zeste::test(schema)]` gives the test a schema of \
                     its own",
                ));
            }
            out.schema = true;
            Ok(())
        } else if meta.path.is_ident("app") {
            if out.app.is_some() {
                return Err(meta.error("`app` is given twice"));
            }
            out.app = Some(meta.value()?.parse()?);
            Ok(())
        } else if meta.path.is_ident("seed") {
            if out.seed.is_some() {
                return Err(meta.error("`seed` is given twice: one SQL file"));
            }
            out.seed = Some(sql_file(&meta, "seed")?);
            Ok(())
        } else if meta.path.is_ident("sql") {
            out.sql.push(sql_file(&meta, "sql")?);
            Ok(())
        } else {
            Err(meta.error(
                "unknown key: expected `schema`, `app = …`, `seed = \"file.sql\"` or \
                 `sql = \"file.sql\"`",
            ))
        }
    });
    syn::parse::Parser::parse2(parser, args)?;
    Ok(out)
}

/// `seed = "…"` or `sql = "…"`: a file's path, as a string.
fn sql_file(meta: &syn::meta::ParseNestedMeta, key: &str) -> Result<LitStr> {
    let value = meta.value()?;
    let expr: Expr = value.parse()?;
    match expr {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(file),
            ..
        }) => Ok(file),
        other => Err(Error::new(
            other.span(),
            format!(
                "`{key}` is the path of an SQL file, from the test's file: `{key} = \
                 \"fixtures/stations.sql\"`"
            ),
        )),
    }
}

/// The application's crate, as `zeste`'s tool knows it: the workspace's
/// `[workspace.metadata.zeste] app = "…"`, else the package's own.
fn app_crate() -> String {
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    crate::metadata::manifest()
        .and_then(|(_, text)| crate::metadata::app(&text))
        .unwrap_or(package)
}

/// `#[zeste::test]`: the function kept as it is, inside a `#[test]` of its
/// name that opens the test's database and application, then runs it.
pub fn expand(args: TokenStream, item: ItemFn) -> Result<TokenStream> {
    let args = parse_args(args)?;
    let sig = &item.sig;
    check_signature(sig)?;
    let name = &sig.ident;
    let attrs = &item.attrs;
    let vis = &item.vis;
    let output = &sig.output;
    let open = open(&args, name);
    let skipped = match output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(..) => quote!(::core::result::Result::Ok(())),
    };
    let mut body = item.clone();
    body.attrs.clear();
    body.vis = syn::Visibility::Inherited;
    Ok(quote! {
        #(#attrs)*
        #[::core::prelude::v1::test]
        #vis fn #name() #output {
            ::zeste::__testing_on!();
            // The plugins' methods on a test (`t.mail()`, `t.jobs()`):
            // traits of their crates, in scope for the test's body.
            #[allow(unused_imports)]
            use ::zeste::testing::__plugins::*;
            #body
            ::zeste::testing::__run(async {
                // Skipped on purpose: ZESTE_TEST_SKIP_DATABASE.
                let ::core::option::Option::Some(test) = #open.await else {
                    return #skipped;
                };
                #name(test).await
            })
        }
    })
}

/// The function is an `async fn` without generics, of one argument (the
/// `Test`).
fn check_signature(sig: &syn::Signature) -> Result<()> {
    if sig.asyncness.is_none() {
        return Err(Error::new(
            sig.fn_token.span(),
            "a `#[zeste::test]` is an `async fn`: `async fn name(t: zeste::testing::Test)`",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(Error::new(
            sig.generics.span(),
            "a `#[zeste::test]` has no generic parameters",
        ));
    }
    if sig.inputs.len() != 1 || matches!(sig.inputs.first(), Some(syn::FnArg::Receiver(_))) {
        return Err(Error::new(
            match sig.inputs.is_empty() {
                true => sig.ident.span(),
                false => sig.inputs.span(),
            },
            "a `#[zeste::test]` takes one argument, the test: `t: zeste::testing::Test`",
        ));
    }
    Ok(())
}

/// What opens the test: its own schema (`schema`) or the one the binary
/// shares, for the application, seeded and given its SQL files.
fn open(args: &TestArgs, name: &syn::Ident) -> TokenStream {
    let app = app(args);
    let seed = match &args.seed {
        Some(file) => quote!(::core::option::Option::Some(::core::include_str!(#file))),
        None => quote!(::core::option::Option::None),
    };
    let sql = args
        .sql
        .iter()
        .map(|file| quote!(::core::include_str!(#file)));
    let binary = quote!(::core::concat!(
        ::core::env!("CARGO_PKG_NAME"),
        "_",
        ::core::env!("CARGO_CRATE_NAME")
    ));
    match args.schema {
        true => quote!(::zeste::testing::__schema(
            #app,
            #binary,
            ::core::stringify!(#name),
            #seed,
            &[#(#sql),*],
        )),
        false => quote!(::zeste::testing::__pinned(#app, #binary, #seed, &[#(#sql),*])),
    }
}

/// The application tested: `app = …`, else the application crate's
/// `app()` (`crate::app()` in its own unit tests).
fn app(args: &TestArgs) -> TokenStream {
    match &args.app {
        Some(app) => quote!(#app),
        None => {
            let krate = app_crate().replace('-', "_");
            let own = std::env::var("CARGO_CRATE_NAME").is_ok_and(|c| c == krate);
            match own {
                // The application's own unit tests.
                true => quote!(crate::app()),
                false => {
                    let krate = syn::Ident::new(&krate, Span::call_site());
                    quote!(::#krate::app())
                }
            }
        }
    }
}
