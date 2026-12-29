//! A chain of calls a function returns, read and grown: `app()`'s
//! `zeste::Application::new(…)` and `api()`'s `zeste::api::Api::new(…)`,
//! each call on a line of its own, as the tool writes them. `add` inserts
//! a domain's line in the first, a resource's in the second (after the
//! last call of its kind); `doctor` and `add resource` read what they
//! mount (`chain_args`).

use syn::Expr;
use syn::spanned::Spanned;

use super::{Refused, after_line, find_fn, indent_of, line_text, offset, parse, tail};

/// A call of a chain: `.method(args)`, where its lines are.
struct Call {
    /// The method's name.
    method: String,
    /// The line of the method's name (where its `.` is expected).
    line: usize,
    /// The line of its closing parenthesis.
    end: usize,
    /// Its arguments, as written.
    args: Vec<String>,
}

/// A chain `root(…).a(…).b(…)`, each call on a line of its own.
struct Chain {
    /// The line of the root's closing parenthesis.
    root_end: usize,
    /// The line the root starts on.
    root_line: usize,
    /// The calls, in order.
    calls: Vec<Call>,
}

/// The chain `expr` is, read from its last call back to its root; refused
/// when its root is not a constructor (`…::new(…)`) or a call is not on a
/// line of its own, which is all the tool knows how to grow.
fn chain(source: &str, expr: &Expr) -> Result<Chain, Refused> {
    let mut calls = Vec::new();
    let mut expr = expr;
    while let Expr::MethodCall(call) = expr {
        calls.push(Call {
            method: call.method.to_string(),
            line: call.method.span().start().line,
            end: call.paren_token.span.close().end().line,
            args: call
                .args
                .iter()
                .map(|arg| {
                    let span = arg.span();
                    source[offset(source, span.start())..offset(source, span.end())].to_owned()
                })
                .collect(),
        });
        expr = &call.receiver;
    }
    calls.reverse();
    // The root is a constructor (`zeste::Application::new(…)`): a chain on
    // another function's result (`bare_app().with(…)`) is not the whole
    // application, and the tool does not edit it.
    let Expr::Call(root) = expr else {
        return Err("it is not a chain of calls on `…::new(…)`".into());
    };
    let constructor = matches!(&*root.func, Expr::Path(path)
        if path.path.segments.len() > 1
            && path.path.segments.last().is_some_and(|segment| segment.ident == "new"));
    if !constructor {
        return Err("it is not a chain of calls on `…::new(…)`".into());
    }
    let chain = Chain {
        root_line: root.span().start().line,
        root_end: root.paren_token.span.close().end().line,
        calls,
    };
    let mut previous = chain.root_end;
    for call in &chain.calls {
        if call.line <= previous || !line_text(source, call.line).trim_start().starts_with('.') {
            return Err(format!(
                "`.{}(…)` is not on a line of its own, as the tool writes it",
                call.method
            ));
        }
        previous = call.end;
    }
    Ok(chain)
}

/// The chain the free function `function` of a file returns.
fn fn_chain(source: &str, function: &str) -> Result<Chain, Refused> {
    let file = parse(source)?;
    let f = find_fn(&file, function).ok_or_else(|| format!("there is no `fn {function}()`"))?;
    let expr = tail(f).ok_or_else(|| format!("`{function}()` does not end with its value"))?;
    chain(source, expr)
}

/// Inserts `.{line}` in the chain that `function` returns: after the last
/// call to the first of `after` that is there, or after the root.
pub fn chain_insert(
    source: &str,
    function: &str,
    line: &str,
    after: &[&str],
) -> Result<String, Refused> {
    let chain = fn_chain(source, function)?;
    if chain
        .calls
        .iter()
        .any(|call| format!(".{}({})", call.method, call.args.join(", ")) == line)
    {
        return Ok(source.to_owned());
    }
    let anchor = after
        .iter()
        .find_map(|name| chain.calls.iter().rev().find(|call| call.method == *name))
        .map_or(chain.root_end, |call| call.end);
    let indent = match chain.calls.first() {
        Some(call) => indent_of(line_text(source, call.line)).to_owned(),
        None => format!("{}    ", indent_of(line_text(source, chain.root_line))),
    };
    let at = after_line(source, anchor);
    let mut out = source.to_owned();
    out.insert_str(at, &format!("{indent}{line}\n"));
    // The root's line may have ended the expression: `new(…)\n}` is fine,
    // `new(…) }` is not what the tool writes.
    Ok(out)
}

/// The arguments of the calls to `method` in the chain `function` returns.
pub fn chain_args(source: &str, function: &str, method: &str) -> Result<Vec<String>, Refused> {
    let chain = fn_chain(source, function)?;
    Ok(chain
        .calls
        .into_iter()
        .filter(|call| call.method == method)
        .flat_map(|call| call.args)
        .collect())
}
