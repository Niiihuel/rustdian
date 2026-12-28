//! HTML blocks, read into the same nodes as Markdown (Fase 3 spec, §6.12.1).

use super::*;

/// How the text between the tags is read: as HTML, or as Markdown in the cells of its tables.
type Look = fn(Vec<String>) -> Leaf;

fn html_leaf(lines: Vec<String>) -> Leaf {
    Leaf { syntax: analyze_html(&lines.join("\n")), lines }
}

/// The elements that take rows for themselves; any other goes between the words.
const BLOCKS: &str = " address article aside blockquote caption center dd details dialog div dl dt fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 header \
    hr iframe li main nav ol p pre script section style summary table tbody td template tfoot th thead title tr ul ";
/// shortcut: what is nested deeper shows as text; no note written by hand gets there.
const DEEPEST: usize = 40;

/// A table with cells that can take several rows or columns.
pub(super) struct HtmlTable {
    /// Every row has every column; what a cell covers is empty.
    pub rows: Vec<Vec<HtmlCell>>,
    pub spans: Spans,
    pub caption: bool,
}

pub(super) struct HtmlCell {
    pub nodes: Vec<Node>,
    pub align: f32,
    pub header: bool,
}

pub(super) fn read_html(source: &str, row: usize) -> Vec<Node> {
    let mut rest = source.trim();
    let mut plain = String::new();
    while let Some((before, after)) = rest.split_once("<!--") {
        plain.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    plain.push_str(rest);
    nodes(&plain, 0., row, 0, html_leaf)
}

/// Whether the first element of a block is still open at its end, and its name.
pub(crate) fn left_open(source: &str) -> Option<String> {
    let tags = tags_in(source);
    let first = tags.first().filter(|tag| tag.start == 0)?;
    let name = name_of(source, first);
    (is_block(&name) && name != "hr" && !source.starts_with("</") && closing(source, &tags, first, &name).is_none()).then_some(name)
}

/// The end of the element that starts with a tag, and where what it holds ends.
pub(crate) fn closing(source: &str, tags: &[Range<usize>], opens: &Range<usize>, name: &str) -> Option<(usize, usize)> {
    let mut depth = 0;
    for tag in tags.iter().filter(|tag| tag.start >= opens.start && name_of(source, tag) == name) {
        depth += if closes(source, tag) { -1 } else { 1 };
        if depth == 0 {
            return Some((tag.start, tag.end));
        }
    }
    None
}

fn name_of(source: &str, tag: &Range<usize>) -> String {
    tag_name(&source[tag.clone()]).to_ascii_lowercase()
}

/// Whether a tag is of an element that takes rows for itself.
pub(crate) fn is_block_tag(tag: &str) -> bool {
    tag.starts_with('<') && is_block(&tag_name(tag).to_ascii_lowercase())
}

fn is_block(name: &str) -> bool {
    BLOCKS.contains(&format!(" {name} "))
}

fn closes(source: &str, tag: &Range<usize>) -> bool {
    source[tag.start..].starts_with("</")
}

/// What an element holds, and where it ends: some end where the next one of their kind starts.
fn within<'a>(source: &'a str, tags: &[Range<usize>], opens: &Range<usize>, name: &str) -> (&'a str, usize) {
    let after = tags.iter().filter(|tag| tag.start > opens.start && !closes(source, tag));
    let next = match name {
        "p" => after.clone().find(|tag| is_block(&name_of(source, tag))),
        "dt" | "dd" => after.clone().find(|tag| matches!(name_of(source, tag).as_str(), "dt" | "dd")),
        _ => None,
    };
    let limit = next.map_or(source.len(), |tag| tag.start);
    let (inside, end) = closing(source, tags, opens, name).filter(|(_, end)| *end <= limit).unwrap_or((limit, limit));
    (&source[opens.end..inside], end)
}

fn align_of(tag: &str) -> Option<f32> {
    match style_of(tag, "text-align").or(attribute(tag, "align"))? {
        "center" => Some(0.5),
        "right" | "end" => Some(1.),
        _ => Some(0.),
    }
}

/// Text with inline tags in one line, with its `<br>`; `None` if there is nothing to see.
fn words(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ").replace("<br/>", "<br>").replace("<br />", "<br>");
    let mut seen = text.clone();
    for tag in tags_in(&text).into_iter().rev().filter(|tag| !matches!(name_of(&text, tag).as_str(), "img" | "br") && !crate::controls::is_control(&name_of(&text, tag))) {
        seen.replace_range(tag, "");
    }
    (!seen.trim().is_empty()).then_some(text)
}

fn text(source: &str, look: Look) -> Option<Leaf> {
    Some(look(words(source)?.split("<br>").map(|line| line.trim().to_owned()).collect()))
}

fn nodes(source: &str, align: f32, row: usize, depth: usize, look: Look) -> Vec<Node> {
    let plain = |source: &str| text(source, look).map(|text| Node::Html(Html { align, level: None, spaced: false, text }));
    let tags = tags_in(source);
    let mut out = Vec::new();
    let mut at = 0;
    for tag in &tags {
        let name = name_of(source, tag);
        if tag.start < at || depth > DEEPEST || !is_block(&name) {
            continue;
        }
        out.extend(plain(&source[at..tag.start]));
        at = tag.end;
        if name == "hr" {
            out.push(Node::Rule);
        } else if !closes(source, tag) {
            let (inside, end) = within(source, &tags, tag, &name);
            let row = row + source[..tag.start].matches('\n').count();
            element(&mut out, &name, &source[tag.clone()], inside, (align, row, depth + 1, look));
            at = end;
        }
    }
    out.extend(plain(&source[at..]));
    out
}

fn element(out: &mut Vec<Node>, name: &str, tag: &str, inside: &str, (align, row, depth, look): (f32, usize, usize, Look)) {
    let nodes = |inside: &str, row: usize, align: f32| nodes(inside, align, row, depth, look);
    let own = if name == "center" { 0.5 } else { align_of(tag).unwrap_or(align) };
    let level = name.strip_prefix('h').and_then(|level| level.parse().ok());
    match name {
        "script" | "style" | "template" | "title" => {}
        "table" => out.extend(table(inside, depth).map(Node::HtmlTable)),
        "ul" | "ol" => {
            let first = (name == "ol").then(|| attribute(tag, "start").and_then(|start| start.parse().ok()).unwrap_or(1));
            let items: Vec<Item> = items(inside, row).into_iter().map(|(inside, row)| Item { task: None, row, nodes: nodes(inside, row, own) }).collect();
            out.extend((!items.is_empty()).then_some(Node::List(first, items)));
        }
        "blockquote" => out.push(Node::Quote(nodes(inside, row, own))),
        "dd" => out.push(Node::Indented([40., 0.], nodes(inside, row, own))),
        "dl" => out.push(Node::Indented([0., GAP], nodes(inside, row, own))),
        "figure" => out.push(Node::Indented([40., GAP], nodes(inside, row, own))),
        "pre" => {
            let mut code = inside.strip_prefix('\n').unwrap_or(inside).to_owned();
            tags_in(inside.strip_prefix('\n').unwrap_or(inside)).into_iter().rev().for_each(|tag| code.replace_range(tag, ""));
            out.push(Node::Code(String::new(), decoded(&code)));
        }
        "details" => {
            let summary = inside.find("<summary").and_then(|from| {
                let tags = tags_in(&inside[from..]);
                let (text, end) = within(&inside[from..], &tags, tags.first()?, "summary");
                Some((self::text(text, look)?, from + end))
            });
            let (summary, from) = summary.unwrap_or_else(|| (leaf(vec!["Detalles".into()]), 0));
            out.push(Node::Details { summary, open: tag.contains(" open"), row, nodes: nodes(&inside[from..], row, own) });
        }
        "iframe" => {
            let size = |name: &str, usual: f32| attribute(tag, name).and_then(|size| size.trim_end_matches("px").parse().ok()).unwrap_or(usual);
            let address = attribute(tag, "src").unwrap_or_default().to_owned();
            out.push(Node::Frame { address, size: [size("width", 300.), size("height", 150.)] });
        }
        _ => {
            let from = out.len();
            out.extend(nodes(inside, row, own));
            if name == "p" || level.is_some() {
                out[from..].iter_mut().for_each(|node| if let Node::Html(html) = node {
                    (html.level, html.spaced) = (level, true);
                });
            }
        }
    }
}

/// What each `<li>` of a list holds, and its row; those of a list inside are not of this one.
fn items(source: &str, row: usize) -> Vec<(&str, usize)> {
    let (mut out, mut depth, mut open): (Vec<_>, usize, Option<usize>) = (Vec::new(), 0, None);
    let mut close = |open: &mut Option<usize>, end: usize| {
        if let Some(from) = open.take() {
            out.push((&source[from..end], row + source[..from].matches('\n').count()));
        }
    };
    for tag in tags_in(source) {
        match (name_of(source, &tag).as_str(), closes(source, &tag)) {
            ("ul" | "ol", false) => depth += 1,
            ("ul" | "ol", true) => depth = depth.saturating_sub(1),
            ("li", closes) if depth == 0 => {
                close(&mut open, tag.start);
                open = (!closes).then_some(tag.end);
            }
            _ => {}
        }
    }
    close(&mut open, source.len());
    out
}

/// The blocks inside a cell of a Markdown table, if it has any.
pub(super) fn cell_blocks(source: &str) -> Option<Vec<Node>> {
    let has = source.contains('<') && tags_in(source).iter().any(|tag| is_block(&name_of(source, tag)));
    has.then(|| nodes(source, 0., 0, 0, leaf))
}

/// The sign that `&amp;` and the like stand for, and the bytes they take.
pub(crate) fn entity(text: &str) -> Option<(char, usize)> {
    let len = text.strip_prefix('&')?.find(';').filter(|len| (1..32).contains(len))? + 2;
    let known = |c: char| c.is_ascii_alphanumeric() || c == '#';
    let source = &text[..len];
    let sign = source[1..len - 1].chars().all(known).then(|| Parser::new(source).find_map(|event| match event {
        Event::Text(text) if *text != *source => text.chars().next().filter(|sign| *sign != '&' || source.eq_ignore_ascii_case("&amp;") || source.starts_with("&#")),
        _ => None,
    }))??;
    Some((sign, len))
}

fn decoded(text: &str) -> String {
    let (mut out, mut at) = (String::new(), 0);
    while let Some(found) = text[at..].find('&').map(|found| found + at) {
        out.push_str(&text[at..found]);
        let (sign, len) = entity(&text[found..]).unwrap_or(('&', 1));
        out.push(sign);
        at = found + len;
    }
    out + &text[at..]
}

/// The largest table that is drawn, in cells: a `colspan` can ask for any number.
const MOST_CELLS: usize = 20_000;

fn table(source: &str, depth: usize) -> Option<HtmlTable> {
    let empty = || HtmlCell { nodes: Vec::new(), align: 0., header: false };
    let cell = |source: &str, align: f32| nodes(source, align, 0, depth, html_leaf);
    let tags = tags_in(source);
    let mut grid: Vec<Vec<Option<HtmlCell>>> = Vec::new();
    let mut spans = Spans::new();
    let mut caption = None;
    let mut taken: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut at = 0;
    for (index, tag) in tags.iter().enumerate() {
        if tag.start < at || closes(source, tag) {
            continue;
        }
        let name = name_of(source, tag);
        match name.as_str() {
            "tr" => grid.push(Vec::new()),
            "caption" => {
                let (inside, end) = within(source, &tags, tag, &name);
                (caption, at) = (Some(cell(inside, 0.5)), end);
            }
            "td" | "th" => {
                // It ends where the next one starts, but for those of a table inside.
                let mut depth = 0;
                let end = tags[index + 1..].iter().find(|tag| {
                    match (name_of(source, tag).as_str(), closes(source, tag)) {
                        ("table", closes) => depth += if closes { -1 } else { 1 },
                        ("td" | "th" | "tr" | "tbody" | "thead" | "tfoot", _) => return depth <= 0,
                        _ => {}
                    }
                    false
                });
                at = end.map_or(source.len(), |tag| tag.start);
                let words = &source[tag.clone()];
                let span = |name: &str| attribute(words, name).and_then(|count| count.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                let size = [span("rowspan"), span("colspan")];
                if grid.is_empty() {
                    grid.push(Vec::new());
                }
                let row = grid.len() - 1;
                let column = (0..).find(|column| !taken.contains(&(row, *column)))?;
                if taken.len() + size[0] * size[1] > MOST_CELLS {
                    return None;
                }
                taken.extend((row..row + size[0]).flat_map(|row| (column..column + size[1]).map(move |column| (row, column))));
                if size != [1, 1] {
                    spans.insert((row, column), size);
                }
                let line = &mut grid[row];
                line.resize_with(line.len().max(column + 1), || None);
                let align = align_of(words).unwrap_or(0.);
                line[column] = Some(HtmlCell { nodes: cell(&source[tag.end..at], align), align, header: name == "th" });
            }
            _ => {}
        }
    }
    let height = grid.len();
    let count = taken.iter().filter(|(row, _)| *row < height).map(|(_, column)| column + 1).max()?;
    if height * count > MOST_CELLS {
        return None;
    }
    let first = usize::from(caption.is_some());
    // A cell cannot go past the last row, nor its rows be shared by those that it covers.
    let mut placed = Spans::new();
    for ((row, column), [rows, columns]) in spans {
        let rows = rows.min(height - row);
        for cell in (row..row + rows).flat_map(|row| (column..column + columns).map(move |column| (row + first, column))) {
            placed.insert(cell, [0, 0]);
        }
        placed.insert((row + first, column), [rows, columns]);
    }
    let mut rows: Vec<Vec<HtmlCell>> = Vec::with_capacity(height + first);
    if let Some(nodes) = caption {
        placed.extend((0..count).map(|column| ((0, column), if column == 0 { [1, count] } else { [0, 0] })));
        rows.push(vec![HtmlCell { nodes, align: 0.5, header: false }]);
    }
    rows.extend(grid.into_iter().map(|row| row.into_iter().map(|cell| cell.unwrap_or_else(empty)).collect()));
    rows.iter_mut().for_each(|row| row.resize_with(count, empty));
    Some(HtmlTable { rows, spans: placed, caption: first == 1 })
}
