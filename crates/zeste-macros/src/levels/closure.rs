//! What each level brings, closed: the levels reachable by the arrows,
//! itself included. A level reached back from itself is a cycle, refused
//! with the way round.

use syn::{Error, Ident, Result};

/// A bit per level reachable from each, by position.
pub(super) fn close(
    name: &Ident,
    variants: &[Ident],
    arrows: &[(usize, Ident, usize)],
) -> Result<Vec<u64>> {
    let n = variants.len();
    let next = |from: usize| arrows.iter().filter(move |a| a.0 == from).map(|a| a.2);
    let mut brings = vec![0u64; n];
    for (start, bits) in brings.iter_mut().enumerate() {
        // A walk from `start`, each level with the way it was reached by.
        let mut seen: Vec<Option<usize>> = vec![None; n];
        let mut stack = vec![start];
        *bits = 1 << start;
        while let Some(at) = stack.pop() {
            for to in next(at) {
                if to == start {
                    return Err(cycle(name, variants, arrows, &seen, start, at));
                }
                if *bits & (1 << to) == 0 {
                    *bits |= 1 << to;
                    seen[to] = Some(at);
                    stack.push(to);
                }
            }
        }
    }
    Ok(brings)
}

/// `Admin` → `Write` → `Admin`: the way back to `start`, said at the
/// arrow that closes it.
fn cycle(
    name: &Ident,
    variants: &[Ident],
    arrows: &[(usize, Ident, usize)],
    seen: &[Option<usize>],
    start: usize,
    last: usize,
) -> Error {
    let mut way = vec![start];
    let mut at = last;
    while at != start {
        way.push(at);
        at = seen[at].unwrap_or(start);
    }
    way.push(start);
    let len = way.len();
    way[1..len - 1].reverse();
    let names: Vec<String> = way.iter().map(|i| format!("`{}`", variants[*i])).collect();
    let span = arrows
        .iter()
        .find(|a| a.0 == last && a.2 == start)
        .map_or(name.span(), |a| a.1.span());
    Error::new(
        span,
        format!(
            "the levels of `{name}` go round: {}; a level brings those below it, never itself back",
            names.join(" → ")
        ),
    )
}
