use crate::{Error, Result, disk};
use serde_json::Value;
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Copy)]
pub(crate) enum Edit<'a> {
    Set(&'a str),
    Append(&'a str),
    Remove,
}

pub(crate) fn at<'a>(mut value: &'a Value, path: &[String]) -> Option<&'a Value> {
    for segment in path {
        value = match value {
            Value::Object(map) => map.get(segment)?,
            Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(value)
}

pub(crate) fn raw_at(text: &str, path: &[String]) -> Result<String> {
    let root = ws(text, 0);
    let (span, _) = locate(
        text,
        root..value_end(text, root),
        path,
        Edit::Set("null"),
        0,
    )?;
    Ok(text[span].to_owned())
}

/// Check selected object paths in a parsed JSON document, including paths that
/// are used for a comparison but not edited. Missing keys are not ambiguous.
pub(crate) fn assert_unique_object_paths(text: &str, paths: &[&[String]]) -> Result<()> {
    fn visit(text: &str, range: Range<usize>, paths: &[&[String]]) -> Result<()> {
        let mut keys = BTreeMap::<&str, (bool, Vec<&[String]>)>::new();
        for path in paths {
            if let Some((key, rest)) = path.split_first() {
                keys.entry(key.as_str()).or_default().1.push(rest);
            }
        }
        if keys.is_empty() || text.as_bytes()[range.start] != b'{' {
            return Ok(());
        }
        for member in members(text, range, true) {
            if let Some(key) = member.key.as_deref() && let Some((seen, children)) = keys.get_mut(key) {
                if *seen {
                    return Err(duplicate_key());
                }
                *seen = true;
                visit(text, member.value, children)?;
            }
        }
        Ok(())
    }
    let root = ws(text, 0);
    visit(text, root..value_end(text, root), paths)
}

pub(crate) fn patch(text: &str, path: &[String], edit: Edit<'_>) -> Result<String> {
    let root = ws(text, 0);
    let end = value_end(text, root);
    let (span, replacement) = locate(text, root..end, path, edit, 0)?;
    let mut out = text.to_owned();
    out.replace_range(span, &replacement);
    Ok(out)
}

fn locate(
    text: &str,
    range: Range<usize>,
    path: &[String],
    edit: Edit<'_>,
    depth: usize,
) -> Result<(Range<usize>, String)> {
    let start = range.start;
    let (open, end) = (text.as_bytes()[start], range.end);
    if path.is_empty() {
        return match edit {
            Edit::Set(raw) => Ok((range, indented(raw, depth))),
            Edit::Append(raw) if open == b'[' => {
                let items = members(text, range, false);
                Ok(insert(start, end, &items, raw, depth))
            }
            _ => Err(shape_error()),
        };
    }
    let object = match open {
        b'{' => true,
        b'[' => false,
        _ => return Err(shape_error()),
    };
    let items = members(text, range, object);
    let index = if object {
        let quoted = &path[0];
        let mut found = items
            .iter()
            .enumerate()
            .filter(|(_, m)| m.key.as_ref() == Some(quoted));
        let first = found.next().map(|(i, _)| i);
        if found.next().is_some() {
            return Err(duplicate_key());
        }
        first
    } else {
        let i = path[0].parse::<usize>().map_err(|_| shape_error())?;
        if i >= items.len() {
            return Err(shape_error());
        }
        Some(i)
    };
    if let Some(i) = index {
        if path.len() == 1 && matches!(edit, Edit::Remove) {
            return Ok((remove_range(&items, i), String::new()));
        }
        return locate(text, items[i].value.clone(), &path[1..], edit, depth + 1);
    }
    if matches!(edit, Edit::Remove) {
        return Err(shape_error());
    }
    let inner = missing(&path[1..], edit, depth + 1);
    let entry = format!("{}: {inner}", quote(&path[0]));
    Ok(insert(start, end, &items, &entry, depth))
}

fn insert(
    start: usize,
    end: usize,
    items: &[Member],
    raw: &str,
    depth: usize,
) -> (Range<usize>, String) {
    if let Some(last) = items.last() {
        let i = last.value.end;
        (i..i, format!(",\n{}{raw}", pad(depth + 1)))
    } else {
        (
            start + 1..end - 1,
            format!("\n{}{raw}\n{}", pad(depth + 1), pad(depth)),
        )
    }
}

fn remove_range(items: &[Member], i: usize) -> Range<usize> {
    let entry = &items[i];
    if let Some(next) = items.get(i + 1) {
        entry.start..next.start
    } else if i > 0 {
        items[i - 1].value.end..entry.value.end
    } else {
        entry.start..entry.value.end
    }
}

fn missing(path: &[String], edit: Edit<'_>, depth: usize) -> String {
    if let Some((key, rest)) = path.split_first() {
        format!(
            "{{\n{}{}: {}\n{}}}",
            pad(depth + 1),
            quote(key),
            missing(rest, edit, depth + 1),
            pad(depth)
        )
    } else {
        match edit {
            Edit::Set(raw) => indented(raw, depth),
            Edit::Append(raw) => format!(
                "[\n{}{}\n{}]",
                pad(depth + 1),
                indented(raw, depth + 1),
                pad(depth)
            ),
            Edit::Remove => unreachable!(),
        }
    }
}

fn quote(key: &str) -> String {
    serde_json::to_string(key).expect("serialize object key")
}
fn pad(depth: usize) -> String {
    "  ".repeat(depth)
}
fn indented(raw: &str, depth: usize) -> String {
    raw.trim().replace('\n', &format!("\n{}", pad(depth)))
}
fn duplicate_key() -> Error {
    Error::new("blocked", "The selected JSON path has a duplicate key. Remove the ambiguity in a text editor and reload.")
}

fn shape_error() -> Error {
    Error::new(
        "invalidValue",
        "The edited field no longer has the required JSON structure.",
    )
}

struct Member {
    key: Option<String>,
    start: usize,
    value: Range<usize>,
}

fn members(text: &str, range: Range<usize>, object: bool) -> Vec<Member> {
    let mut i = ws(text, range.start + 1);
    let mut result = Vec::new();
    while i < range.end - 1 {
        let start = i;
        let key = if object {
            let end = str_end(text, i);
            let key = disk::parse(&text[i..end]).expect("validated key");
            i = ws(text, ws(text, end) + 1);
            match key {
                Value::String(s) => Some(s),
                _ => unreachable!(),
            }
        } else {
            None
        };
        let end = value_end(text, i);
        result.push(Member {
            key,
            start,
            value: i..end,
        });
        let after = ws(text, end);
        if after >= range.end - 1 {
            break;
        }
        i = ws(text, after + 1);
    }
    result
}

fn ws(text: &str, i: usize) -> usize {
    i + text.as_bytes()[i..]
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\r' | b'\n' | b'\t'))
        .count()
}

fn str_end(text: &str, start: usize) -> usize {
    let b = text.as_bytes();
    let mut i = start + 1;
    loop {
        match b[i] {
            b'"' => return i + 1,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
}

// The complete document was parsed before patching. Only identify byte spans here;
// every byte outside the changed subtree stays untouched (including opaque state fields).
fn value_end(text: &str, start: usize) -> usize {
    let b = text.as_bytes();
    match b[start] {
        b'"' => str_end(text, start),
        b'{' | b'[' => {
            let mut depth = 1;
            let mut i = start + 1;
            while depth != 0 {
                match b[i] {
                    b'"' => {
                        i = str_end(text, i);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => depth -= 1,
                    _ => (),
                }
                i += 1;
            }
            i
        }
        _ => {
            start
                + b[start..]
                    .iter()
                    .take_while(|&&v| {
                        !matches!(v, b',' | b'}' | b']' | b' ' | b'\r' | b'\n' | b'\t')
                    })
                    .count()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_preserves_other_bytes_and_removes_any_position() {
        let original = "{\n  \"first\": 1.00e3,  \"inner\" : {\"值\": [ 1, 2, {\"key\":\"}\\\"[\"} ]},\n\"last\":true\n}\n";
        let path = ["inner".into(), "值".into(), "1".into()];
        let edited = patch(original, &path, Edit::Set("19")).unwrap();
        assert_eq!(edited, original.replace("1, 2,", "1, 19,"));
        for name in ["first", "inner", "last"] {
            let removed = patch(original, &[name.to_string()], Edit::Remove).unwrap();
            let map = disk::parse_object(&removed).unwrap();
            assert!(map.get(name).is_none());
            assert_eq!(map.as_object().unwrap().len(), 2);
        }
        let path = ["missing".into(), "rules".into()];
        let added = patch(original, &path, Edit::Append("\"tool\"")).unwrap();
        assert_eq!(
            disk::parse_object(&added).unwrap()["missing"]["rules"][0],
            "tool"
        );
    }

    #[test]
    fn refuses_duplicate_occurrences_on_edited_path() {
        let file = r#"{"mcpServers":{},"mcpServers":{}}"#;
        let path = ["mcpServers".into(), "beta".into()];
        assert!(patch(file, &path, Edit::Set("{}")).is_err());
    }
}
