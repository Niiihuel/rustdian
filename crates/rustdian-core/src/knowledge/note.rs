use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

pub use serde_yaml_ng::{Mapping as PropertyMap, Value as PropertyValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wikilink {
    /// Half-open UTF-8 byte range of the entire link, including brackets.
    pub range: Range<usize>,
    pub target: String,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub key: String,
    pub value: PropertyValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frontmatter {
    /// UTF-8 byte range including both delimiters and the closing line break, if present.
    pub span: Range<usize>,
    pub properties: Vec<Property>,
}

#[derive(Debug, thiserror::Error)]
pub enum FrontmatterError {
    #[error("unterminated YAML frontmatter")]
    Unterminated,
    #[error("invalid YAML frontmatter: {0}")]
    InvalidYaml(#[from] serde_yaml_ng::Error),
    #[error("YAML frontmatter must be a mapping with string keys")]
    InvalidProperties,
    #[error("{0}")]
    InvalidValue(&'static str),
}

/// Parses the opening YAML mapping in source order. An invalid header has no renderable span.
pub fn parse_frontmatter(markdown: &str) -> Result<Option<Frontmatter>, FrontmatterError> {
    let Some((yaml, span)) = frontmatter_ranges(markdown)? else {
        return Ok(None);
    };
    let properties = match serde_yaml_ng::from_str(&markdown[yaml])? {
        PropertyValue::Null => Vec::new(),
        PropertyValue::Mapping(mapping) => mapping
            .into_iter()
            .map(|(key, value)| match key {
                PropertyValue::String(key) => Ok(Property { key, value }),
                _ => Err(FrontmatterError::InvalidProperties),
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(FrontmatterError::InvalidProperties),
    };
    Ok(Some(Frontmatter { span, properties }))
}

/// The original marks where the word starts; the parser, where it stopped.
fn wrong_word(yaml: &str, error: &serde_yaml_ng::Error) -> usize {
    let text = error.to_string();
    let at = error.location().map_or(0, |place| place.index()).min(yaml.len());
    if let Some(key) = text.split_once("duplicate entry with key \"").and_then(|(_, rest)| rest.split_once('"')) {
        let starts = yaml.match_indices(key.0).map(|(at, _)| at).filter(|at| *at == 0 || yaml[..*at].ends_with('\n'));
        return starts.filter(|at| yaml[at + key.0.len()..].trim_start().starts_with(':')).nth(1).unwrap_or(0);
    }
    if !yaml.get(at..).is_some_and(|rest| rest.starts_with(':')) {
        return at;
    }
    let line = yaml[..at].rfind('\n').map_or(0, |end| end + 1);
    let value = |from: usize, to: usize| yaml[from..to].rfind(": ").map(|colon| from + colon + 2);
    let indent = yaml[line..at].len() - yaml[line..at].trim_start().len();
    // An indented line goes on with the value of the one before.
    let before = line.checked_sub(1).filter(|_| indent > 0 && text.contains("mapping values"));
    let before = before.and_then(|end| value(yaml[..end].rfind('\n').map_or(0, |end| end + 1), end));
    value(line, at).or(before).unwrap_or(line + indent)
}

/// A header that cannot be read: where it ends and the byte where the problem is.
pub fn bad_frontmatter(markdown: &str) -> Option<(usize, usize)> {
    let (yaml, span) = frontmatter_ranges(markdown).ok()??;
    let at = match parse_frontmatter(markdown) {
        Ok(_) => return None,
        Err(FrontmatterError::InvalidYaml(error)) => wrong_word(&markdown[yaml.clone()], &error),
        Err(_) => 0,
    };
    let mut at = (yaml.start + at).min(yaml.end);
    while !markdown.is_char_boundary(at) {
        at -= 1;
    }
    Some((span.end, at))
}

pub fn parse_property_value(value: &str) -> Result<PropertyValue, FrontmatterError> {
    Ok(serde_yaml_ng::from_str(value)?)
}

pub fn format_frontmatter(
    properties: &[Property],
    crlf: bool,
    bom: bool,
) -> Result<String, FrontmatterError> {
    let mut yaml = if bom {
        "\u{feff}".to_owned()
    } else {
        String::new()
    };
    if properties.is_empty() {
        return Ok(yaml);
    }
    let values: serde_yaml_ng::Mapping = properties
        .iter()
        .map(|property| {
            (
                PropertyValue::String(property.key.clone()),
                property.value.clone(),
            )
        })
        .collect();
    yaml.push_str("---\n");
    yaml.push_str(&format_yaml(&values)?);
    yaml.push_str("---\n");
    Ok(if crlf {
        yaml.replace('\n', "\r\n")
    } else {
        yaml
    })
}

/// Layout measured in the spec, §10: lists indented by two, double quotes, empty nulls.
fn write_entry(key: &str, value: &PropertyValue, indent: usize, out: &mut String) {
    out.push_str(&" ".repeat(indent));
    out.push_str(&scalar(key));
    out.push(':');
    write_value(value, indent, out);
}

fn write_value(value: &PropertyValue, indent: usize, out: &mut String) {
    match value {
        PropertyValue::Null => out.push('\n'),
        PropertyValue::Sequence(items) if !items.is_empty() => {
            out.push('\n');
            for item in items {
                out.push_str(&" ".repeat(indent + 2));
                out.push('-');
                match item {
                    PropertyValue::Null => out.push_str(" \n"),
                    // The first line of what it holds goes beside the dash.
                    PropertyValue::Sequence(items) if !items.is_empty() => write_inside(item, indent + 2, out),
                    PropertyValue::Mapping(entries) if !entries.is_empty() => write_inside(item, indent + 2, out),
                    item => write_value(item, indent + 2, out),
                }
            }
        }
        PropertyValue::Mapping(entries) if !entries.is_empty() => {
            out.push('\n');
            for (key, value) in entries {
                write_entry(key.as_str().unwrap_or_default(), value, indent + 2, out);
            }
        }
        PropertyValue::String(text)
            if text.contains('\n')
                && !text.starts_with([' ', '\n'])
                && !text.ends_with('\n')
                && !text.contains('\r') =>
        {
            out.push_str(" |-\n");
            for line in text.split('\n') {
                if !line.is_empty() {
                    out.push_str(&" ".repeat(indent + 2));
                    out.push_str(line);
                }
                out.push('\n');
            }
        }
        PropertyValue::String(text) => {
            out.push(' ');
            out.push_str(&scalar(text));
            out.push('\n');
        }
        value => {
            out.push(' ');
            out.push_str(&serde_yaml_ng::to_string(value).unwrap_or_default());
        }
    }
}

fn write_inside(item: &PropertyValue, indent: usize, out: &mut String) {
    let mut inside = String::new();
    write_value(item, indent, &mut inside);
    out.push(' ');
    out.push_str(inside.trim_start());
}

/// A whole file of YAML, such as a base, in the layout of the properties.
pub fn format_yaml(entries: &serde_yaml_ng::Mapping) -> Result<String, FrontmatterError> {
    let mut body = String::new();
    for (key, value) in entries {
        write_entry(key.as_str().unwrap_or_default(), value, 0, &mut body);
    }
    // Anything the plain layout cannot express falls back to the serializer.
    if !entries.is_empty() && !serde_yaml_ng::from_str::<serde_yaml_ng::Mapping>(&body).is_ok_and(|read| read == *entries) {
        body = serde_yaml_ng::to_string(entries)?;
    }
    Ok(body)
}

/// Plain when it reads back as the same text, otherwise quoted, with the quotes that need no escapes.
fn scalar(text: &str) -> String {
    let plain = !text.contains(['\n', '\r'])
        && serde_yaml_ng::from_str::<serde_yaml_ng::Mapping>(&format!("{text}: {text}")).is_ok_and(
            |read| {
                read.len() == 1
                    && read
                        .iter()
                        .all(|(key, value)| key.as_str() == Some(text) && value.as_str() == Some(text))
            },
        );
    if plain {
        text.to_owned()
    } else if text.contains('"') && !text.contains(['\'', '\n', '\r', '\t']) {
        format!("'{text}'")
    } else {
        serde_json::Value::from(text).to_string()
    }
}

/// Uses the same delimiters for both Properties and body links, even if the enclosed YAML is invalid.
/// Where the text starts, after the header.
pub(super) fn frontmatter_span(markdown: &str) -> usize {
    frontmatter_ranges(markdown).ok().flatten().map_or(0, |(_, span)| span.end)
}

fn frontmatter_ranges(
    markdown: &str,
) -> Result<Option<(Range<usize>, Range<usize>)>, FrontmatterError> {
    fn marker(line: &str) -> &str {
        line.trim_end_matches(['\n', '\r', ' ', '\t'])
    }

    let mut lines = markdown.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return Ok(None);
    };
    if marker(first.trim_start_matches('\u{feff}')) != "---" {
        return Ok(None);
    }

    let mut start = first.len();
    for line in lines {
        let end = start + line.len();
        if matches!(marker(line), "---" | "...") {
            return Ok(Some((first.len()..start, 0..end)));
        }
        start = end;
    }
    Err(FrontmatterError::Unterminated)
}

/// Without footnotes `[^1]: text` would be the address of a link.
fn parse(body: &str) -> Parser<'_> {
    Parser::new_ext(body, Options::ENABLE_FOOTNOTES)
}

/// Parses body wikilinks in source order, ignoring delimited YAML, Markdown code and HTML.
pub fn parse_wikilinks(markdown: &str) -> Vec<Wikilink> {
    let body_start = frontmatter_ranges(markdown)
        .ok()
        .flatten()
        .map_or(0, |(_, span)| span.end);
    let body = &markdown[body_start..];
    let mut links = Vec::new();
    let mut cursor = 0;
    for (event, range) in parse(body).into_offset_iter() {
        if matches!(event, Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) | Event::Code(_) | Event::InlineHtml(_)) {
            if cursor < range.start {
                scan_links(&body[cursor..range.start], body_start + cursor, &mut links);
            }
            cursor = cursor.max(range.end);
        }
    }
    scan_links(&body[cursor..], body_start + cursor, &mut links);
    links
}

/// Decode a vault destination from Markdown syntax while leaving external URLs to the renderer.
pub fn markdown_link_target(url: &str) -> Option<String> {
    if url.is_empty() || url.starts_with("//") || url.split(['/', '#']).next()?.contains(':') {
        return None;
    }
    let (path, fragment) = url.split_once('#').map_or((url, None), |(path, fragment)| (path, Some(fragment)));
    let path = decode_link_component(path).unwrap_or_else(|| path.to_owned());
    if path.contains(['#', '\r', '\n']) { return None; }
    match fragment {
        Some(fragment) => Some(format!("{path}#{}", decode_link_component(fragment).unwrap_or_else(|| fragment.to_owned()))),
        None => Some(path),
    }
}

/// A path as the url of a Markdown link has it, escaping only what the original does.
pub fn escape_link(path: &str) -> String {
    let mut out = String::new();
    for ch in path.chars() {
        match ch {
            ' ' | '\\' | '\0'..='\x08' | '\x0b'..='\x1f' => out.push_str(&format!("%{:02X}", u32::from(ch))),
            _ => out.push(ch),
        }
    }
    out
}

fn decode_link_component(value: &str) -> Option<String> {
    let mut bytes = value.bytes();
    let mut result = Vec::with_capacity(value.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            result.push((high * 16 + low) as u8);
        } else {
            result.push(byte);
        }
    }
    String::from_utf8(result).ok()
}

/// The link a property holds; text around it makes it no link at all.
pub fn value_link(value: &str) -> Option<Wikilink> {
    if !value.starts_with('[') {
        return None;
    }
    parse_internal_links(value).pop().filter(|link| link.range == (0..value.len()))
}

/// The links in the YAML header. There a link is always a whole quoted value.
fn property_links(header: &str) -> Vec<Wikilink> {
    let mut links = Vec::new();
    let mut offset = 0;
    for line in header.split_inclusive('\n') {
        let mut at = 0;
        while let Some(open) = line[at..].find(['"', '\'']).map(|found| at + found) {
            let quote = &line[open..=open];
            let Some(close) = line[open + 1..].find(quote).map(|found| open + 1 + found) else { break };
            let value = line[..open].trim_end().chars().next_back().is_none_or(|c| ":-[,{".contains(c));
            if let Some(link) = value_link(&line[open + 1..close]).filter(|_| value) {
                links.push(Wikilink { range: offset + open + 1..offset + close, ..link });
            }
            at = close + 1;
        }
        offset += line.len();
    }
    links
}

/// Every link of a note to another file, in source order, with those of its properties.
pub fn parse_internal_links(markdown: &str) -> Vec<Wikilink> {
    let start = frontmatter_span(markdown);
    let mut links = parse_wikilinks(markdown);
    links.extend(property_links(&markdown[..start]));
    for (event, range) in parse(&markdown[start..]).into_offset_iter() {
        let target = match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => markdown_link_target(&dest_url),
            _ => None,
        };
        if let Some(target) = target {
            let range = range.start + start..range.end + start;
            links.retain(|link| link.range.end <= range.start || link.range.start >= range.end);
            links.push(Wikilink { range, target, alias: None });
        }
    }
    links.sort_by_key(|link| link.range.start);
    links
}

pub(crate) fn inline_tags(markdown: &str) -> Vec<String> {
    let body_start = frontmatter_ranges(markdown)
        .ok()
        .flatten()
        .map_or(0, |(_, span)| span.end);
    let body = &markdown[body_start..];
    let links = parse_wikilinks(body);
    let mut tags = Vec::new();
    let mut in_code = false;
    for (event, range) in parse(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            _ => {}
        }
        if in_code || !matches!(event, Event::Text(_)) {
            continue;
        }
        for (offset, _) in body[range.clone()].match_indices('#') {
            let offset = offset + range.start;
            if body[..offset]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '#' | '\\' | '_'))
                || links.iter().any(|link| link.range.contains(&offset))
            {
                continue;
            }
            let tag: String = body[offset + 1..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
                .collect();
            if tag
                .chars()
                .any(|c| c.is_alphabetic() || matches!(c, '_' | '-'))
            {
                tags.push(tag);
            }
        }
    }
    tags
}

fn scan_links(input: &str, offset: usize, links: &mut Vec<Wikilink>) {
    let bytes = input.as_bytes();
    let mut start = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i..] {
            [b'\\', b'\\' | b'[' | b']', ..] => {
                i += 2;
                continue;
            }
            [b'[', b'[', ..] => {
                start = Some(i);
                i += 2;
                continue;
            }
            [b']', b']', ..] => {
                if let Some(open) = start.take() {
                    let inner = &input[open + 2..i];
                    let (target, alias) = inner
                        .split_once('|')
                        .map_or((inner, None), |(target, alias)| (target, Some(alias)));
                    // In a table the bar is written `\|`.
                    let target = if alias.is_some() { target.strip_suffix('\\').unwrap_or(target) } else { target }.trim();
                    if !target.is_empty() {
                        links.push(Wikilink {
                            range: offset + open..offset + i + 2,
                            target: target.to_owned(),
                            alias: alias.map(|alias| alias.trim().to_owned()),
                        });
                    }
                }
                i += 2;
                continue;
            }
            [b'\r' | b'\n', ..] => start = None,
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_holds_no_links() {
        let targets = |text| parse_wikilinks(text).into_iter().map(|link| link.target).collect::<Vec<_>>();
        assert_eq!(targets("a <!-- [[no]] --> [[si]] <b>[[va]]</b> %%[[ve]]%%"), ["si", "va", "ve"]);
        assert_eq!(targets("<!-- a\n\n[[no]] --> [[no]]\n\n[[si]]"), ["si"]);
    }

    #[test]
    fn a_footnote_is_no_link() {
        let targets = |text| parse_internal_links(text).into_iter().map(|link| link.target).collect::<Vec<_>>();
        assert_eq!(targets("a[^1] [b] [[c]]\n\n[^1]: pie\n[^2]: [[d]]\n\n[b]: e.md\n"), ["e.md", "c", "d"]);
    }

    #[test]
    fn code_has_no_tags() {
        assert_eq!(inline_tags("#a\n\n```c\n#include <x>\n```\n\n    #indented\n\n`#no` y #b"), ["a", "b"]);
    }

    #[test]
    fn a_property_is_a_link_only_when_it_is_nothing_else() {
        let note = "---\nrel: \"[[A]]\"\nlista:\n  - '[[B#x|b]]'\n  - texto\nen: [\"[[C]]\", \"no [[D]]\"]\ncrudo: [[E]]\nmd: \"[f](F.md)\"\nespacio: \" [[G]] \"\n---\n\"[[H]]\"\n";
        let links = parse_internal_links(note);
        assert_eq!(links.iter().map(|link| link.target.as_str()).collect::<Vec<_>>(), ["A", "B#x", "C", "F.md", "H"]);
        assert_eq!(&note[links[1].range.clone()], "[[B#x|b]]");
        assert_eq!(&note[links[3].range.clone()], "[f](F.md)");
    }
}
