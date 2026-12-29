//! A copy's name read: `parse` gives the `Asked` of
//! `gare--cover_256.webp` (its image, its operations, its type), with
//! `operation` and `color` for each `--` part. `None` for a name that is
//! not a copy's.

use super::{Asked, Kind, Operation};

/// A `contain` background as RGBA: a name (`transparent`, `white`,
/// `grey`…) or 3, 4, 6 or 8 hexadecimal digits (`f80`, `ff880080`).
pub(super) fn color(text: &str) -> Option<[u8; 4]> {
    let named = match text {
        "transparent" | "tr" => Some([0, 0, 0, 0]),
        "white" => Some([255, 255, 255, 255]),
        "black" => Some([0, 0, 0, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 128, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        "gray" | "grey" => Some([128, 128, 128, 255]),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let hex = |s: &str| u8::from_str_radix(s, 16).ok();
    let digit = |c: char| hex(&c.to_string()).map(|v| v * 17);
    let chars: Vec<char> = text.chars().collect();
    match chars.len() {
        3 | 4 => {
            let mut out = [255; 4];
            for (i, c) in chars.iter().enumerate() {
                out[i] = digit(*c)?;
            }
            Some(out)
        }
        6 | 8 if text.is_ascii() => {
            let mut out = [255; 4];
            for i in 0..chars.len() / 2 {
                out[i] = hex(&text[i * 2..i * 2 + 2])?;
            }
            Some(out)
        }
        _ => None,
    }
}

/// One `--` part of a copy's name: `resize_…`, `contain_…`, `cover_…`.
fn operation(text: &str) -> Option<Operation> {
    let mut parts = text.split('_');
    let name = parts.next()?;
    let params: Vec<&str> = parts.collect();
    let number = |i: usize| -> Option<u32> {
        match params.get(i) {
            None => Some(0),
            Some(p) => p.parse().ok(),
        }
    };
    match name {
        "resize" | "size" | "sz" | "s" | "scale" | "sc" if params.len() <= 2 => {
            Some(Operation::Resize(number(0)?, number(1)?))
        }
        "contain" | "ct" if params.len() <= 3 => {
            let width = match number(0)? {
                0 => 128,
                w => w,
            };
            let height = match number(1)? {
                0 => width,
                h => h,
            };
            let background = match params.get(2) {
                Some(c) => color(c)?,
                None => [0, 0, 0, 0],
            };
            Some(Operation::Contain(width, height, background))
        }
        "cover" | "co" if params.len() <= 2 => {
            let width = match number(0)? {
                0 => 128,
                w => w,
            };
            let height = match number(1)? {
                0 => width,
                h => h,
            };
            Some(Operation::Cover(width, height))
        }
        _ => None,
    }
}

/// Reads a copy's key; `None` for a key that names no copy.
pub(super) fn parse(key: &str) -> Option<Asked> {
    let (folder, name) = match key.rsplit_once('/') {
        Some((folder, name)) => (folder, name),
        None => ("", key),
    };
    let (base, kind) = name.rsplit_once('.')?;
    let kind = match kind.to_ascii_lowercase().as_str() {
        "webp" => Kind::Webp,
        "png" => Kind::Png,
        "jpg" | "jpeg" => Kind::Jpeg,
        _ => return None,
    };
    let parts: Vec<&str> = base.split("--").collect();
    // The operations are the last parts: a name may hold `--` itself.
    let mut first = parts.len();
    while first > 1 && operation(parts[first - 1]).is_some() {
        first -= 1;
    }
    if first == parts.len() {
        return None;
    }
    let stem = parts[..first].join("--");
    if stem.is_empty() {
        return None;
    }
    Some(Asked {
        folder: folder.to_owned(),
        stem,
        operations: parts[first..].iter().filter_map(|p| operation(p)).collect(),
        kind,
    })
}
