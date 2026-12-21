//! Which route a request's path reaches: the one rule both servers follow.
//!
//! A path reaches a route only as the route declares it. Each `/` divides
//! the path into segments, and the path must have the declared segments,
//! no more and no fewer: `/order/` and `/order//` are other paths than
//! `/order`, and so is `//order`. A declared segment is matched as it is
//! written; a segment written `{name}` takes any segment that is not empty,
//! with its `%XX` escapes decoded once (`a%2Fb` is the value `a/b`). A path
//! whose decoded segment is not UTF-8 reaches no route. Where two declared
//! paths both take a path, the one whose first differing segment is written
//! out wins over the one that takes any segment there: `/items/new` wins
//! over `/items/{id}`.
//!
//! `corvid serve` calls this module from the runtime. A built server is a
//! separate program that cannot depend on the runtime, so `corvid build`
//! writes this file's text into the server it generates
//! (`ROUTE_PATH_SOURCE`). That is why this file uses only the standard library and
//! names nothing else in the crate, and why its tests live beside it in
//! `route_path_tests.rs`.

/// The segments named in `pattern`, by name with their decoded values, when
/// `path` reaches a route declared at `pattern`; `None` when it does not.
/// `path` is the request's path as sent, without its query string.
pub fn reaches(pattern: &str, path: &str) -> Option<Vec<(String, String)>> {
    let mut declared = pattern.split('/');
    let mut given = path.split('/');
    let mut named = Vec::new();
    loop {
        match (declared.next(), given.next()) {
            (None, None) => return Some(named),
            (Some(part), Some(text)) => match part.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
                Some(name) => {
                    if text.is_empty() {
                        return None;
                    }
                    named.push((name.to_string(), decoded(text)?));
                }
                None if part == text => {}
                None => return None,
            },
            _ => return None,
        }
    }
}

/// Whether `path` has an empty segment after its leading `/`: a trailing
/// slash, or two slashes together. Such a path reaches only a route whose
/// declared path has an empty segment in the same place.
pub fn has_empty_segment(path: &str) -> bool {
    path != "/" && path.split('/').skip(1).any(|segment| segment.is_empty())
}

/// Whether a path both patterns take reaches `first` before `second`: true
/// when, at the first segment where they differ, `first` writes the segment
/// out and `second` takes any segment there.
pub fn outranks(first: &str, second: &str) -> bool {
    let named = |part: &str| part.starts_with('{') && part.ends_with('}');
    for (one, other) in first.split('/').zip(second.split('/')) {
        match (named(one), named(other)) {
            (false, true) => return true,
            (true, false) => return false,
            _ => {}
        }
    }
    false
}

/// A path segment with its `%XX` escapes decoded, or `None` when the result
/// is not UTF-8. A `%` not followed by two hexadecimal digits is kept as it
/// is.
pub fn decoded(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%' && index + 2 < bytes.len())
            .then(|| hex(bytes[index + 1]).zip(hex(bytes[index + 2])))
            .flatten();
        match escaped {
            Some((high, low)) => {
                out.push(high * 16 + low);
                index += 3;
            }
            None => {
                out.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn hex(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}
