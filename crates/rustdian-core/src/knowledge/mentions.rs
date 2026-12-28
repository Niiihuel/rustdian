//! Mentions of a note and the text shown around them. Rules measured in the spec, §11.

use std::ops::Range;

use super::{parse_frontmatter, parse_internal_links};

/// Characters kept on each side of a mention when the line is long.
const CROP: usize = 100;

/// Occurrences of `names` outside links and frontmatter, with the index of the name found.
pub fn unlinked_mentions(text: &str, names: &[&str]) -> Vec<(Range<usize>, usize)> {
    let folded = text.to_lowercase();
    let names = names
        .iter()
        .enumerate()
        .map(|(i, name)| (i, name.to_lowercase()))
        .filter(|(_, name)| !name.is_empty() && folded.contains(name.as_str()))
        .collect::<Vec<_>>();
    if names.is_empty() {
        return Vec::new();
    }
    let links = parse_internal_links(text);
    let body = parse_frontmatter(text)
        .ok()
        .flatten()
        .map_or(0, |frontmatter| frontmatter.span.end);
    let mut found = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if offset >= body {
            for (index, name) in &names {
                found.extend(
                    word_ranges(line, name)
                        .into_iter()
                        .map(|range| (offset + range.start..offset + range.end, *index))
                        .filter(|(range, _)| {
                            links.iter().all(|link| {
                                link.range.end <= range.start || link.range.start >= range.end
                            })
                        }),
                );
            }
        }
        offset += line.len();
    }
    found.sort_by_key(|(range, index)| (range.start, *index));
    found
}

/// Whole-word, case-insensitive matches of an already lowercase `name`.
fn word_ranges(line: &str, name: &str) -> Vec<Range<usize>> {
    let mut folded = String::new();
    let mut boundaries = Vec::new();
    for (i, ch) in line.char_indices() {
        boundaries.push((folded.len(), i));
        folded.extend(ch.to_lowercase());
    }
    boundaries.push((folded.len(), line.len()));
    let original = |index| {
        boundaries
            .binary_search_by_key(&index, |(folded, _)| *folded)
            .ok()
            .map(|i| boundaries[i].1)
    };
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    folded
        .match_indices(name)
        .filter_map(|(start, found)| {
            let end = original(start + found.len())?;
            let start = original(start)?;
            (!line[..start].chars().next_back().is_some_and(word)
                && !line[end..].chars().next().is_some_and(word))
            .then_some(start..end)
        })
        .collect()
}

/// A paragraph, heading, list item or code block that `[[note#^id]]` can point to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteBlock {
    pub range: Range<usize>,
    /// The block as read, without Markdown marks other than those of a heading.
    pub text: String,
    pub id: Option<String>,
    /// 1 to 6 for headings.
    pub heading: Option<u8>,
}

/// The blocks of a note, leaving out its frontmatter.
pub fn note_blocks(markdown: &str) -> Vec<NoteBlock> {
    let start = super::parse_frontmatter(markdown).ok().flatten().map_or(0, |fm| fm.span.end);
    let mut found: Vec<NoteBlock> = Vec::new();
    for range in blocks(&markdown[start..]) {
        let range = range.start + start..range.end + start;
        let source = &markdown[range.clone()];
        let (body, id) = split_block_id(source);
        // An id alone in its paragraph names the block above it.
        if let (true, Some(id), Some(above)) = (body.is_empty(), id, found.last_mut()) {
            above.id = Some(id.to_owned());
            continue;
        }
        let level = heading_level(source);
        let text = if level.is_some() || is_fence(source) { body.to_owned() } else { without_footnotes(&plain_text(body), markdown) };
        found.push(NoteBlock { range, text, id: id.map(str::to_owned), heading: level });
    }
    found
}

/// Writes `id` as the name of `block`, where Obsidian looks for it.
pub fn insert_block_id(markdown: &str, block: &NoteBlock, id: &str) -> String {
    let own_line = block.heading.is_some() || markdown[block.range.clone()].contains("\n|") || is_fence(&markdown[block.range.clone()]);
    let mark = if own_line { format!("\n\n^{id}") } else { format!(" ^{id}") };
    let mut text = markdown.to_owned();
    text.insert_str(block.range.end, &mark);
    text
}

fn split_block_id(block: &str) -> (&str, Option<&str>) {
    let at = block.rfind(char::is_whitespace).map_or(0, |at| at + 1);
    let id = block[at..].strip_prefix('^').filter(|id| {
        !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    if id.is_some() { (block[..at].trim_end(), id) } else { (block, None) }
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

fn heading_level(line: &str) -> Option<u8> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with([' ', '\t'])).then_some(level as u8)
}

/// Without the `[^1]:` of a footnote and the marks of the notes that exist; the others are read as their name.
fn without_footnotes(text: &str, markdown: &str) -> String {
    let text = text.strip_prefix("[^").and_then(|rest| rest.split_once("]: ")).map_or(text, |(_, note)| note);
    let mut parts = text.split("[^");
    let mut read = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match part.split_once(']') {
            Some((name, rest)) if !name.is_empty() && !name.contains(char::is_whitespace) => {
                if !markdown.contains(&format!("[^{name}]:")) {
                    read.push_str(name);
                }
                read.push_str(rest);
            }
            _ => read.extend(["[^", part]),
        }
    }
    read
}

fn plain_text(block: &str) -> String {
    let mut text = String::new();
    for line in block.lines() {
        let line = line.trim().trim_start_matches(['>', ' ']);
        let item = line.strip_prefix(['-', '*', '+']).and_then(|rest| rest.strip_prefix(' '));
        let line = item.unwrap_or(line);
        let task = line.strip_prefix('[').and_then(|rest| rest.get(1..)?.strip_prefix("] "));
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(task.filter(|_| item.is_some()).unwrap_or(line));
    }
    for link in super::parse_wikilinks(&text).into_iter().rev() {
        text.replace_range(link.range, link.alias.as_deref().unwrap_or(&link.target));
    }
    ["**", "~~", "==", "*", "`"].iter().fold(text, |text, mark| text.replace(mark, ""))
}

/// Headings, code blocks, paragraphs and single list items, in order, without the blank lines between them.
fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut open = false;
    let mut fence = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let end = start + line.trim_end().len();
        if fence && let Some(block) = blocks.last_mut() {
            block.end = end;
            fence = !is_fence(line);
            open = fence;
            continue;
        }
        if end == start {
            open = false;
            continue;
        }
        let heading = heading_level(line).is_some();
        fence = is_fence(line);
        let item = line.trim_start();
        let item = item.starts_with(['-', '*', '+'])
            || line.starts_with("[^") && line.contains("]:")
            || item.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(". ");
        match blocks.last_mut().filter(|_| open && !item && !heading && !fence) {
            Some(block) => block.end = end,
            None => blocks.push(start..end),
        }
        open = !heading;
    }
    blocks
}

/// Text around `marks` (byte ranges of one line) and the marks relative to it.
/// `extra` adds that many blocks before and after; `full` shows the whole block.
pub fn mention_snippet(
    text: &str,
    marks: &[Range<usize>],
    full: bool,
    extra: (usize, usize),
) -> (String, Vec<Range<usize>>) {
    let (Some(first), Some(last)) = (marks.first(), marks.last()) else {
        return Default::default();
    };
    let (mut prefix, mut suffix) = ("", "");
    let range = if full || extra != (0, 0) {
        let blocks = blocks(text);
        let at = blocks.partition_point(|block| block.end <= first.start);
        match blocks.get(at) {
            Some(_) => {
                let from = blocks[at.saturating_sub(extra.0)].start;
                from..blocks[(at + extra.1).min(blocks.len() - 1)].end
            }
            None => first.start..last.end,
        }
    } else {
        let start = text[..first.start].rfind('\n').map_or(0, |at| at + 1);
        let end = text[last.end..].find('\n').map_or(text.len(), |at| last.end + at);
        let end = start + text[start..end].trim_end().len();
        let from = text[start..first.start]
            .char_indices()
            .rev()
            .nth(CROP - 1)
            .map_or(start, |(at, _)| start + at);
        let to = text[last.end..end.max(last.end)]
            .char_indices()
            .nth(CROP)
            .map_or(end.max(last.end), |(at, _)| last.end + at);
        if from > start {
            prefix = "...";
        }
        if to < end {
            suffix = "...";
        }
        from..to
    };
    let marks = marks
        .iter()
        .map(|mark| {
            mark.start - range.start + prefix.len()..mark.end - range.start + prefix.len()
        })
        .collect();
    (format!("{prefix}{}{suffix}", &text[range]), marks)
}
