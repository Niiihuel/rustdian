//! Resaltado de sintaxis Markdown y bloques de código usando **Tree-sitter**.
//!
//! - Gramática de bloques: `tree_sitter_md::LANGUAGE`
//! - Gramática inline: `tree_sitter_md::INLINE_LANGUAGE`
//! - Bloques de código embebidos: `rust`, `javascript`/`typescript`, `python`, `json`, `toml`, `css`, `html`.
//! - Extrae también en vivo el esquema de encabezados (`OutlineHeading`), `#etiquetas` y `[[wikilinks]]`.

use std::ops::Range;

use tree_sitter::{Node, Parser};

use crate::tables::split_row;

/// Clasificación a nivel de bloque para cada línea del documento (estilos visuales en el editor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineBlockKind {
    #[default]
    Normal,
    Heading(u8),
    CodeFence,
    CodeBody,
    Blockquote,
    ThematicBreak,
    ListItem,
    /// The `===` or `---` under a heading.
    Underline,
    TableRow,
    Footnote,
    /// The properties as they are written, and whether they cannot be read.
    Header(bool),
}

/// Token semántico de resaltado de sintaxis (mapeado a los tokens `--code-*` y `--text-*` de `AppTheme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HighlightKind {
    HeadingMarker,
    HeadingText,
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    Link,
    /// From `(` to `)`, where the icon of external links goes.
    LinkEnd,
    LinkPipe,
    WikiLink,
    Highlight,
    /// Where the header stops being valid.
    BadHeader,
    /// The circle that gives a highlight its color.
    HighlightColor(char),
    Footnote,
    /// The `^name` that ends a block.
    BlockId,
    /// The arrow from a footnote to where it is used.
    BackLink,
    Tag,
    ListMarker,
    /// The brackets of an HTML tag, and the signs of code while reading.
    HtmlTag,
    /// A formula with its `$`, and whether it goes on its own line.
    Formula(bool),
    /// One that nothing closes yet, which stays as text.
    OpenFormula,
    /// The text of `[text]` without an address.
    BareLink,
    /// The `$` of a formula.
    MathMark,
    /// An element of HTML with its tags.
    Html(Html),
    /// The brackets of a task.
    TaskMarker,
    /// `[!type]` of a callout.
    CalloutType,
    QuoteMarker,
    FenceMarker,
    Keyword,
    String,
    Comment,
    Function,
    Property,
    Value,
    Operator,
    Important,
    Regex,
    Punctuation,
}

/// Rango coloreado en bytes UTF-8 relativos al inicio de una línea.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub range: Range<usize>,
    pub kind: HighlightKind,
}

/// Bytes of a line that Live Preview hides until the caret touches `owner`, in bytes of the document.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Mark {
    pub range: Range<usize>,
    pub owner: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinkTarget {
    Note(String),
    Url(String),
    Tag(String),
    /// The footnote with a number, while reading.
    Footnote(usize),
    /// A use of a footnote: which one, and how many there are before.
    FootnoteUse(usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineLink {
    pub range: Range<usize>,
    pub target: LinkTarget,
}

/// What an element of HTML does to its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Html {
    Bold,
    Italic,
    Underline,
    Strike,
    Mark,
    Key,
    Code,
    Sub,
    Sup,
    Small,
    Big,
    Link,
    /// Between quotation marks.
    Quote,
    Color(u32),
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// HTML that can be drawn, and its source.
    Html(String),
    /// A formula in lines of its own, and its source.
    Math(String),
    Code(Option<String>),
    Callout,
    Table,
    /// A line with only `![[target]]`, and its width.
    Embed(String),
}

/// Lines that Live Preview shows as one piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub lines: Range<usize>,
    pub kind: BlockKind,
}

/// Encabezado detectado en vivo para el panel Esquema (Outline).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineHeading {
    pub level: u8,
    pub text: String,
    pub line: usize,
}

/// Resultado completo del análisis Tree-sitter sobre un documento Markdown.
#[derive(Debug, Clone, Default)]
pub struct SyntaxAnalysis {
    pub line_kinds: Vec<LineBlockKind>,
    pub line_spans: Vec<Vec<HighlightSpan>>,
    pub line_marks: Vec<Vec<Mark>>,
    pub line_links: Vec<Vec<LineLink>>,
    /// How deep the list item of each line is; zero outside lists.
    pub line_levels: Vec<usize>,
    pub blocks: Vec<Block>,
    pub headings: Vec<OutlineHeading>,
    pub tags: Vec<String>,
    pub outgoing_links: Vec<String>,
}

/// Analiza un documento Markdown completo usando Tree-sitter (`tree-sitter-md` + gramáticas de código).
pub fn analyze_markdown(source: &str) -> SyntaxAnalysis {
    let lines: Vec<(usize, &str)> = compute_line_offsets(source);
    let line_count = lines.len().max(1);
    let mut analysis = SyntaxAnalysis {
        line_kinds: vec![LineBlockKind::Normal; line_count],
        line_spans: vec![Vec::new(); line_count],
        line_marks: vec![Vec::new(); line_count],
        line_links: vec![Vec::new(); line_count],
        line_levels: vec![0; line_count],
        blocks: Vec::new(),
        headings: Vec::new(),
        tags: Vec::new(),
        outgoing_links: Vec::new(),
    };

    if source.is_empty() {
        return analysis;
    }

    let mut block_parser = Parser::new();
    if block_parser
        .set_language(&tree_sitter_md::LANGUAGE.into())
        .is_err()
    {
        return analysis;
    }
    let mut inline_parser = Parser::new();
    let _ = inline_parser.set_language(&tree_sitter_md::INLINE_LANGUAGE.into());

    let Some(block_tree) = block_parser.parse(source, None) else {
        return analysis;
    };

    let bytes = source.as_bytes();
    let mut inline_nodes: Vec<(usize, usize)> = Vec::new();
    let mut code_blocks: Vec<(Option<String>, usize, usize)> = Vec::new();

    walk_block_node(
        block_tree.root_node(),
        source,
        bytes,
        &lines,
        &mut analysis,
        &mut inline_nodes,
        &mut code_blocks,
    );

    // 2. Parseo inline real con `tree-sitter-md` (`INLINE_LANGUAGE`)
    for (start_byte, end_byte) in inline_nodes {
        if start_byte >= end_byte || end_byte > source.len() {
            continue;
        }
        let mut inline = Inline { document: true, ..Inline::new(source, &lines, &mut analysis) };
        inline.formulas(start_byte..end_byte);
        if let Some(tree) = inline_parser.parse(&source[start_byte..end_byte], None) {
            inline.walk(tree.root_node(), start_byte);
        }
        inline.html();
        inline.obsidian(start_byte..end_byte);
        inline.open_marks(start_byte..end_byte);
    }

    // 3. Resaltado Tree-sitter dentro de bloques de código cercados
    for (lang, start_byte, end_byte) in code_blocks {
        if start_byte >= end_byte || end_byte > source.len() {
            continue;
        }
        let code_slice = &source[start_byte..end_byte];
        if let Some(lang_name) = lang.as_deref() {
            let code_spans = crate::code::highlight(lang_name, code_slice, start_byte, false);
            for (abs_range, kind) in code_spans {
                push_doc_span(&lines, &mut analysis.line_spans, abs_range, kind);
            }
        }
    }

    // Deduplicar tags y outgoing links preservando orden de aparición
    dedup_preserve_order(&mut analysis.tags);
    dedup_preserve_order(&mut analysis.outgoing_links);

    mark_footnotes(&lines, &mut analysis);
    mark_formulas(source, &lines, &mut analysis);
    mark_comments(source, &lines, &mut analysis);
    for (row, (_, line)) in lines.iter().enumerate().filter(|(row, _)| analysis.line_kinds[*row] == LineBlockKind::Normal) {
        let line = line.trim();
        if let Some((target, _, len)) = crate::reading::embed_at(line)
            && len == line.len()
        {
            analysis.blocks.push(Block { lines: row..row + 1, kind: BlockKind::Embed(target) });
        }
    }
    // An element of HTML can hold what would be blocks on their own.
    let elements: Vec<Range<usize>> = analysis.blocks.iter().filter(|block| matches!(block.kind, BlockKind::Html(_))).map(|block| block.lines.clone()).collect();
    if !elements.is_empty() {
        analysis.blocks.retain(|block| !elements.iter().any(|element| element.start < block.lines.start && block.lines.start < element.end));
    }
    analysis
}

/// A piece of text without blocks: every line is analyzed as part of one paragraph.
pub(crate) fn analyze_inline(source: &str) -> SyntaxAnalysis {
    let lines = compute_line_offsets(source);
    let mut analysis = SyntaxAnalysis {
        line_spans: vec![Vec::new(); lines.len()],
        line_marks: vec![Vec::new(); lines.len()],
        line_links: vec![Vec::new(); lines.len()],
        ..SyntaxAnalysis::default()
    };
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_md::INLINE_LANGUAGE.into()).is_ok() {
        let mut inline = Inline::new(source, &lines, &mut analysis);
        inline.formulas(0..source.len());
        if let Some(tree) = parser.parse(source, None) {
            inline.walk(tree.root_node(), 0);
        }
        inline.html();
        inline.obsidian(0..source.len());
    }
    analysis
}

/// Resalta un bloque de código suelto por línea (usado en Modo Lectura).
pub fn highlight_code_block(lang: &str, code: &str) -> Vec<Vec<HighlightSpan>> {
    let lines = compute_line_offsets(code);
    let mut per_line = vec![Vec::new(); lines.len().max(1)];
    for (abs_range, kind) in crate::code::highlight(lang, code, 0, true) {
        push_doc_span(&lines, &mut per_line, abs_range, kind);
    }
    for spans in &mut per_line {
        spans.sort_by_key(|s| (s.range.start, s.range.end));
    }
    per_line
}

fn walk_block_node(
    node: Node<'_>,
    source: &str,
    bytes: &[u8],
    lines: &[(usize, &str)],
    analysis: &mut SyntaxAnalysis,
    inline_nodes: &mut Vec<(usize, usize)>,
    code_blocks: &mut Vec<(Option<String>, usize, usize)>,
) {
    let kind = node.kind();
    let start_row = node.start_position().row;
    let end_row = node.end_position().row;

    // The rows after one with every cell empty, which the table has already taken.
    let taken = |block: &Block| block.kind == BlockKind::Table && block.lines.contains(&start_row);
    if kind != "section" && analysis.blocks.last().is_some_and(taken) {
        return;
    }

    match kind {
        "atx_heading" => {
            let mut level = 1u8;
            let mut heading_text = String::new();
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                match child.kind() {
                    marker if marker.starts_with("atx_h") => {
                        level = marker.as_bytes()[5] - b'0';
                        push_doc_span(
                            lines,
                            &mut analysis.line_spans,
                            child.byte_range(),
                            HighlightKind::HeadingMarker,
                        );
                    }
                    "inline" => {
                        if let Ok(txt) = child.utf8_text(bytes) {
                            heading_text = txt.trim().to_string();
                        }
                        push_doc_span(
                            lines,
                            &mut analysis.line_spans,
                            child.byte_range(),
                            HighlightKind::HeadingText,
                        );
                        inline_nodes.push((child.start_byte(), child.end_byte()));
                    }
                    _ => {}
                }
            }
            if start_row < analysis.line_kinds.len() {
                analysis.line_kinds[start_row] = LineBlockKind::Heading(level);
            }
            if !heading_text.is_empty() {
                analysis.headings.push(OutlineHeading {
                    level,
                    text: heading_text,
                    line: start_row,
                });
            }
            return;
        }
        "setext_heading" => {
            let underline = end_row - usize::from(node.end_position().column == 0);
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if child.kind() == "paragraph" {
                    let level = if lines[underline].1.trim_start().starts_with('=') { 1 } else { 2 };
                    let text = child.utf8_text(bytes).unwrap_or_default().trim().to_owned();
                    analysis.line_kinds[start_row..underline].fill(LineBlockKind::Heading(level));
                    analysis.headings.push(OutlineHeading { level, text, line: start_row });
                }
            }
            analysis.line_kinds[underline] = LineBlockKind::Underline;
        }
        "pipe_table" => {
            let mut end = (end_row + usize::from(node.end_position().column > 0)).min(lines.len());
            // The grammar ends the table at a row with every cell empty; Obsidian does not.
            while lines.get(end).is_some_and(|(_, line)| line.trim_start().starts_with('|')) {
                end += 1;
            }
            analysis.line_kinds[start_row..end].fill(LineBlockKind::TableRow);
            analysis.blocks.push(Block { lines: start_row..end, kind: BlockKind::Table });
            for (row, (start, line)) in lines.iter().enumerate().take(end).skip(start_row) {
                let mut from = 0;
                for cell in split_row(line).into_iter().chain([line.len()..line.len()]) {
                    analysis.line_spans[row].push(HighlightSpan { range: from..cell.start, kind: HighlightKind::Punctuation });
                    from = if row == start_row + 1 { cell.start } else { cell.end };
                }
                inline_nodes.extend(split_row(line).into_iter().map(|cell| (start + cell.start, start + cell.end)));
            }
            return;
        }
        "list_item" => {
            let depth = std::iter::successors(Some(node), Node::parent).filter(|node| node.kind() == "list_item").count();
            analysis.line_levels[start_row] = depth;
        }
        "fenced_code_block" => {
            let end = (end_row + usize::from(node.end_position().column > 0)).min(lines.len());
            let mut lang: Option<String> = None;
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                match child.kind() {
                    "fenced_code_block_delimiter" => {
                        let r = child.start_position().row;
                        if r < analysis.line_kinds.len() {
                            analysis.line_kinds[r] = LineBlockKind::CodeFence;
                        }
                        push_doc_span(
                            lines,
                            &mut analysis.line_spans,
                            child.byte_range(),
                            HighlightKind::FenceMarker,
                        );
                    }
                    "info_string" => {
                        if let Ok(txt) = child.utf8_text(bytes) {
                            let first = txt.split_whitespace().next().unwrap_or("").trim();
                            if !first.is_empty() {
                                lang = Some(first.to_lowercase());
                            }
                        }
                        push_doc_span(
                            lines,
                            &mut analysis.line_spans,
                            child.byte_range(),
                            HighlightKind::FenceMarker,
                        );
                    }
                    "code_fence_content" => {
                        let cs = child.start_position().row;
                        let ce = child.end_position().row;
                        for r in cs..=ce.min(analysis.line_kinds.len().saturating_sub(1)) {
                            if analysis.line_kinds[r] == LineBlockKind::Normal {
                                analysis.line_kinds[r] = LineBlockKind::CodeBody;
                            }
                        }
                        code_blocks.push((lang.clone(), child.start_byte(), child.end_byte()));
                    }
                    _ => {}
                }
            }
            analysis.blocks.push(Block { lines: start_row..end, kind: BlockKind::Code(lang) });
            return;
        }
        "indented_code_block" => {
            for (row, (start, line)) in lines.iter().enumerate().take(end_row + usize::from(node.end_position().column > 0)).skip(start_row) {
                let text = line.trim();
                if !text.is_empty() {
                    let from = start + line.len() - line.trim_start().len();
                    push_doc_span(&lines[row..=row], &mut analysis.line_spans[row..=row], from..from + text.len(), HighlightKind::InlineCode);
                }
            }
            return;
        }
        "html_block" => {
            let from = node.start_byte();
            let mut text = &source[node.byte_range()];
            // While editing an element goes on to its end, over any empty lines.
            if let Some(name) = crate::reading::left_open(text) {
                let whole = &source[from..];
                let tags = tags_in(whole);
                if let Some((_, end)) = crate::reading::closing(whole, &tags, &tags[0], &name) {
                    text = &whole[..end];
                }
            }
            for tag in tags_in(&source[node.byte_range()]) {
                let from = node.start_byte() + tag.start;
                for (part, kind) in tag_colors(&text[tag]) {
                    push_doc_span(lines, &mut analysis.line_spans, from + part.start..from + part.end, kind);
                }
            }
            let rows = text.trim_end().lines().count();
            // An image on its own stays in the line, like the ones between words.
            if !text.starts_with("<img") && crate::reading::draws_html(text) && node.start_position().column == 0 {
                let text = text.trim_end().to_owned();
                analysis.blocks.push(Block { lines: start_row..start_row + rows, kind: BlockKind::Html(text) });
            }
            return;
        }
        "block_quote" => {
            let end = (end_row + usize::from(node.end_position().column > 0)).min(lines.len());
            let first = lines[start_row].1.trim_start_matches([' ', '>']);
            if node.parent().is_none_or(|parent| parent.kind() != "block_quote") && callout_head(first).is_some() {
                analysis.blocks.push(Block { lines: start_row..end, kind: BlockKind::Callout });
                let (start, line) = lines[start_row];
                let from = start + line.len() - first.len();
                let len = first.find(']').map_or(0, |at| at + 1);
                push_doc_span(lines, &mut analysis.line_spans, from..from + len, HighlightKind::CalloutType);
            }
            for r in start_row..end {
                if analysis.line_kinds[r] == LineBlockKind::Normal {
                    analysis.line_kinds[r] = LineBlockKind::Blockquote;
                }
            }
        }
        "block_quote_marker" => {
            push_doc_span(
                lines,
                &mut analysis.line_spans,
                node.byte_range(),
                HighlightKind::QuoteMarker,
            );
            return;
        }
        "thematic_break" => {
            if start_row < analysis.line_kinds.len() {
                analysis.line_kinds[start_row] = LineBlockKind::ThematicBreak;
            }
            return;
        }
        "list_marker_minus"
        | "list_marker_plus"
        | "list_marker_star"
        | "list_marker_dot"
        | "list_marker_parenthesis"
        | "task_list_marker_checked"
        | "task_list_marker_unchecked" => {
            if start_row < analysis.line_kinds.len()
                && analysis.line_kinds[start_row] == LineBlockKind::Normal
            {
                analysis.line_kinds[start_row] = LineBlockKind::ListItem;
            }
            let hl = if kind.starts_with("task_list") {
                HighlightKind::TaskMarker
            } else {
                HighlightKind::ListMarker
            };
            push_doc_span(lines, &mut analysis.line_spans, node.byte_range(), hl);
            // The grammar only knows the tasks with a space or an x.
            if let Some((start, line)) = lines.get(start_row).filter(|_| hl == HighlightKind::ListMarker) {
                let from = (node.end_byte() - start).min(line.len());
                let mut chars = line[from..].chars();
                if chars.next() == Some('[')
                    && let Some(state) = chars.next()
                    && chars.as_str().starts_with("] ")
                {
                    let from = start + from;
                    push_doc_span(lines, &mut analysis.line_spans, from..from + 2 + state.len_utf8(), HighlightKind::TaskMarker);
                }
            }
            return;
        }
        "inline" => {
            inline_nodes.push((node.start_byte(), node.end_byte()));
            return;
        }
        _ => {}
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_block_node(
            child,
            source,
            bytes,
            lines,
            analysis,
            inline_nodes,
            code_blocks,
        );
    }
}

/// What the inline pass collects, in lines of the document.
struct Inline<'a> {
    source: &'a str,
    lines: &'a [(usize, &'a str)],
    analysis: &'a mut SyntaxAnalysis,
    /// Bytes where `[[`, `#` and the like are plain text.
    literal: Vec<Range<usize>>,
    /// The texts of links, where an address is not another link.
    texts: Vec<Range<usize>>,
    formulas: Vec<Range<usize>>,
    tags: Vec<Range<usize>>,
    /// A whole note, whose comments are looked for apart.
    document: bool,
}

impl<'a> Inline<'a> {
    fn new(source: &'a str, lines: &'a [(usize, &'a str)], analysis: &'a mut SyntaxAnalysis) -> Self {
        Self { source, lines, analysis, literal: Vec::new(), texts: Vec::new(), formulas: Vec::new(), tags: Vec::new(), document: false }
    }

    fn formulas(&mut self, slice: Range<usize>) {
        for (range, _, display) in crate::math::formulas(&self.source[slice.clone()]) {
            let range = slice.start + range.start..slice.start + range.end;
            let text = &self.source[range.clone()];
            // shortcut: a formula that starts in the middle of a line has to end there.
            if text.contains('\n') {
                continue;
            }
            self.span(range.clone(), HighlightKind::Formula(display));
            for (part, kind) in crate::math::colors(text) {
                self.span(range.start + part.start..range.start + part.end, kind);
            }
            self.literal.push(range.clone());
            self.formulas.push(range);
        }
    }

    /// Pairs the tags; one alone stays as written.
    fn html(&mut self) {
        let mut open: Vec<Range<usize>> = Vec::new();
        for range in std::mem::take(&mut self.tags) {
            let tag = &self.source[range.clone()];
            let Some(name) = tag.strip_prefix("</").map(|name| name.trim_end_matches('>').trim()) else {
                open.push(range);
                continue;
            };
            let same = |start: &Range<usize>| tag_name(&self.source[start.clone()]).eq_ignore_ascii_case(name);
            let Some(at) = open.iter().rposition(same) else { continue };
            let start = open[at].clone();
            open.truncate(at);
            let whole = start.start..range.end;
            let (kind, target) = element(&self.source[start.clone()]);
            self.mark(start, &whole);
            self.mark(range, &whole);
            self.span(whole.clone(), HighlightKind::Html(kind));
            if let Some(target) = target {
                self.link(whole, target);
            }
        }
    }

    fn span(&mut self, range: Range<usize>, kind: HighlightKind) {
        push_doc_span(self.lines, &mut self.analysis.line_spans, range, kind);
    }

    fn mark(&mut self, range: Range<usize>, owner: &Range<usize>) {
        self.literal.push(range.clone());
        for (line, range) in split_lines(self.lines, range) {
            self.analysis.line_marks[line].push(Mark { range, owner: owner.clone() });
        }
    }

    fn link(&mut self, range: Range<usize>, target: LinkTarget) {
        for (line, range) in split_lines(self.lines, range) {
            self.analysis.line_links[line].push(LineLink { range, target: target.clone() });
        }
    }

    fn walk(&mut self, node: Node<'_>, base: usize) {
        let at = |node: Node<'_>| base + node.start_byte()..base + node.end_byte();
        let range = at(node);
        if self.formulas.iter().any(|known| known.start <= range.start && range.end <= known.end) {
            return;
        }
        // `~~a~~` comes as one strikethrough inside another; together they are one element.
        let owner = node.parent().filter(|parent| parent.kind() == node.kind()).map_or(range.clone(), at);
        let mut cursor = node.walk();
        match node.kind() {
            "strikethrough" if !self.source[owner.clone()].starts_with("~~") => {}
            kind @ ("strong_emphasis" | "emphasis" | "strikethrough") => {
                self.span(
                    range,
                    match kind {
                        "strong_emphasis" => HighlightKind::Bold,
                        "emphasis" => HighlightKind::Italic,
                        _ => HighlightKind::Strikethrough,
                    },
                );
                for child in node.children(&mut cursor).filter(|child| child.kind() == "emphasis_delimiter") {
                    self.mark(at(child), &owner);
                }
            }
            "code_span" => {
                self.span(range.clone(), HighlightKind::InlineCode);
                for child in node.children(&mut cursor).filter(|child| child.kind() == "code_span_delimiter") {
                    self.mark(at(child), &range);
                }
                self.literal.push(range);
                return;
            }
            "inline_link" => {
                let mut children = node.children(&mut cursor);
                let mut find = |kind| children.find(|child| child.kind() == kind).map(at);
                let (text, url) = (find("link_text"), find("link_destination"));
                let (Some(text), Some(url)) = (text, url) else { return };
                self.span(range.clone(), HighlightKind::Punctuation);
                self.span(text.end + 1..range.end, HighlightKind::LinkEnd);
                self.span(text.clone(), HighlightKind::Link);
                self.span(url.clone(), HighlightKind::Link);
                self.mark(range.start..text.start, &range);
                self.mark(text.end..range.end, &range);
                let target = self.source[url].trim_matches(['<', '>']);
                let target = match is_url(target) {
                    true => LinkTarget::Url(target.to_owned()),
                    false => LinkTarget::Note(target.replace("%20", " ")),
                };
                self.link(range.clone(), target);
                self.literal.push(text.end..range.end);
                self.texts.push(text);
            }
            "uri_autolink" => {
                let url = range.start + 1..range.end - 1;
                self.mark(range.start..url.start, &range);
                self.mark(url.end..range.end, &range);
                self.link(range.clone(), LinkTarget::Url(self.source[url.clone()].to_owned()));
                self.span(url, HighlightKind::Link);
                self.literal.push(range);
                return;
            }
            "backslash_escape" => {
                self.mark(range.start..range.start + 1, &range);
                self.span(range.start..range.start + 1, HighlightKind::Punctuation);
                self.literal.push(range);
                return;
            }
            "html_tag" if self.source[range.clone()].starts_with("<!--") => {
                self.span(range.clone(), HighlightKind::Comment);
                self.literal.push(range);
                return;
            }
            "html_tag" => {
                for (part, kind) in tag_colors(&self.source[range.clone()]) {
                    self.span(range.start + part.start..range.start + part.end, kind);
                }
                self.literal.push(range.clone());
                self.tags.push(range);
                return;
            }
            _ => {}
        }
        for child in node.children(&mut node.walk()) {
            self.walk(child, base);
        }
    }

    fn is_literal(&self, at: usize) -> bool {
        self.literal.iter().any(|range| range.contains(&at))
    }

    /// The syntax of Obsidian that the Markdown grammar does not know.
    fn obsidian(&mut self, slice: Range<usize>) {
        let source = self.source;
        let mut at = slice.start;
        while at < slice.end {
            let rest = &source[at..slice.end];
            let line = rest.split('\n').next().unwrap_or(rest);
            let next = rest.chars().next().map_or(1, char::len_utf8);
            if self.is_literal(at) {
                at += next;
                continue;
            }
            let before = source[slice.start..at].chars().next_back();
            // The end of the element that opens here with `open` and closes with `close`.
            let closed = |open: &str, close: &str| {
                let inner = line.strip_prefix(open)?;
                let len = inner.find(close).filter(|len| *len > 0)?;
                Some((at + open.len()..at + open.len() + len, at + open.len() + len + close.len()))
            };
            if let Some((inner, end)) = closed("[[", "]]").filter(|(inner, _)| self.document || !source[inner.clone()].contains("[[")) {
                let range = at..end;
                let (target, alias) = source[inner.clone()].split_once('|').map_or((&source[inner.clone()], None), |(target, alias)| (target, Some(alias)));
                // In tables the pipe comes escaped.
                let target = target.trim_end_matches('\\');
                if !target.trim().is_empty() {
                    self.analysis.outgoing_links.push(target.trim().to_owned());
                }
                self.span(at - usize::from(before == Some('!'))..end, HighlightKind::Punctuation);
                self.span(inner.clone(), HighlightKind::WikiLink);
                let shown = alias.filter(|alias| !alias.is_empty()).map_or(inner.start, |alias| inner.end - alias.len());
                // A title of the same note goes without its `#`.
                let shown = shown + usize::from(alias.is_none() && target.len() > 1 && target.starts_with('#'));
                if shown > inner.start {
                    self.span(shown - 1..shown, HighlightKind::LinkPipe);
                }
                self.mark(at..shown, &range);
                self.mark(inner.end..end, &range);
                self.link(range, LinkTarget::Note(target.trim().to_owned()));
                self.literal.push(at..end);
                at = end;
            } else if let Some((inner, end)) = closed("==", "==").filter(|(inner, _)| !source[inner.clone()].starts_with([' ', '='])) {
                self.span(at..end, HighlightKind::Highlight);
                let color = crate::commands::circle(&source[inner.start..]);
                let start = inner.start + color.map_or(0, char::len_utf8);
                if let Some(color) = color {
                    self.span(at..end, HighlightKind::HighlightColor(color));
                }
                self.mark(at..start, &(at..end));
                self.mark(inner.end..end, &(at..end));
                at = inner.start;
                self.literal.push(inner.end..end);
            } else if let Some((_, end)) = closed("%%", "%%").filter(|_| !self.document) {
                self.span(at..end, HighlightKind::Comment);
                at = end;
            } else if let Some((inner, end)) = closed("[^", "]").filter(|(inner, _)| !source[inner.clone()].contains(' ')) {
                self.footnote(at..end, inner);
                at = end;
            } else if let Some((inner, end)) = closed("^[", "]") {
                self.footnote(at..end, inner);
                at = end;
            } else if (line.starts_with("https://") || line.starts_with("http://")) && !before.is_some_and(char::is_alphanumeric) && !self.texts.iter().any(|text| text.contains(&at)) {
                let len = line.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>')).unwrap_or(line.len());
                let len = line[..len].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '"', '\'', '*', '_', '~']).len();
                self.span(at..at + len, HighlightKind::Link);
                self.link(at..at + len, LinkTarget::Url(line[..len].to_owned()));
                self.literal.push(at..at + len);
                at += len;
            } else if line.starts_with('#') && before.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[')) {
                let name = &line[1..];
                let len = name.find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '/')).unwrap_or(name.len());
                if name[..len].chars().any(char::is_alphabetic) {
                    let tag = &line[..len + 1];
                    self.analysis.tags.push(tag.to_owned());
                    self.span(at..at + tag.len(), HighlightKind::Tag);
                    self.link(at..at + tag.len(), LinkTarget::Tag(tag.to_owned()));
                }
                at += len + 1;
            } else if let Some(len) = block_id(&source[at..]) {
                self.span(at..at + len, HighlightKind::BlockId);
                at += len;
            } else {
                at += next;
            }
        }
    }
}

impl Inline<'_> {
    fn footnote(&mut self, whole: Range<usize>, inner: Range<usize>) {
        self.span(whole.clone(), HighlightKind::Footnote);
        self.span(whole.start..inner.start, HighlightKind::Punctuation);
        self.span(inner.end..whole.end, HighlightKind::Punctuation);
        self.literal.push(whole);
    }

    /// What nothing closes yet shows as if it reached the end of its paragraph, or of its line.
    fn open_marks(&mut self, slice: Range<usize>) {
        const PAIRS: [&str; 2] = ["~~", "=="];
        let source = self.source;
        let mut open: Vec<HighlightKind> = Vec::new();
        let mut at = slice.start;
        while let Some(ch) = source[at..slice.end].chars().next() {
            let line = source[at..slice.end].split('\n').next().unwrap_or_default();
            let end = at + line.len();
            if self.is_literal(at) || !matches!(ch, '*' | '_' | '~' | '=' | '`' | '[') {
                at += ch.len_utf8();
                continue;
            }
            let run = line.len() - line.trim_start_matches(ch).len();
            let before = source[slice.start..at].chars().next_back();
            let next = line[run..].chars().next().filter(|c| !c.is_whitespace());
            // One before a sign needs a space or another sign on its left.
            let loose = before.is_none_or(|c| !c.is_alphanumeric());
            let opens = next.is_some_and(|c| loose || (ch != '_' && !c.is_ascii_punctuation()));
            match ch {
                '`' => {
                    self.span(at..end, HighlightKind::InlineCode);
                    self.mark(at..at + run, &(at..end));
                    at = end;
                }
                '[' => at = self.bracket(at, line, at == slice.start),
                '*' | '_' if opens => {
                    let kinds: &[HighlightKind] = match run {
                        1 => &[HighlightKind::Italic],
                        2 => &[HighlightKind::Bold],
                        _ => &[HighlightKind::Bold, HighlightKind::Italic],
                    };
                    if !kinds.iter().any(|kind| open.contains(kind)) {
                        open.extend(kinds);
                        kinds.iter().for_each(|kind| self.span(at..slice.end, *kind));
                        self.mark(at..at + run.min(3), &(at..end));
                    }
                    at += run;
                }
                '~' | '=' if run >= 2 && next.is_some() => {
                    let kind = if line.starts_with(PAIRS[0]) { HighlightKind::Strikethrough } else { HighlightKind::Highlight };
                    if !open.contains(&kind) {
                        open.push(kind);
                        self.span(at..slice.end, kind);
                        self.mark(at..at + run, &(at..end));
                    }
                    at += run;
                }
                _ => at += run,
            }
        }
    }

    /// A `[` that is not part of a link, and where what it holds ends.
    fn bracket(&mut self, at: usize, line: &str, first: bool) -> usize {
        // The state of a task, or the type of a callout.
        let mut chars = line.chars().skip(1);
        if first && (line.starts_with("[!") || (chars.next().is_some() && chars.next() == Some(']') && chars.next() == Some(' '))) {
            return at + 1;
        }
        let double = line.starts_with("[[");
        let mut depth = 0;
        let close = line.char_indices().find(|(_, c)| {
            depth += i32::from(*c == '[') - i32::from(*c == ']');
            depth == 0
        });
        let Some(close) = close.map(|(close, _)| close).filter(|_| !double) else {
            let id = line.rfind('^').filter(|id| block_id(&line[*id..]).is_some());
            let end = at + id.unwrap_or(line.len());
            let inner = at + 1 + usize::from(double);
            self.span(inner..end, HighlightKind::BareLink);
            self.span(at..inner, HighlightKind::Punctuation);
            return end;
        };
        let (inner, rest) = (at + 1..at + close, &line[close + 1..]);
        let whole = at..at + close + 1;
        if ["(", "[", ":", " ["].iter().any(|next| rest.starts_with(next)) {
            let reference = rest.strip_prefix('[').and_then(|rest| rest.find(']')).map_or(0, |len| len + 2);
            let whole = at..whole.end + reference;
            self.span(whole.clone(), HighlightKind::Punctuation);
            self.span(inner.clone(), HighlightKind::Link);
            self.mark(at..inner.start, &whole);
            self.mark(inner.end..whole.end, &whole);
            return whole.end;
        }
        self.span(whole.clone(), HighlightKind::Punctuation);
        self.span(inner, HighlightKind::BareLink);
        whole.end
    }
}

/// How long the `^name` that starts here is, if it ends the line.
fn block_id(text: &str) -> Option<usize> {
    let name = text.strip_prefix('^')?;
    let len = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(name.len());
    let last = name[len..].is_empty() || name[len..].starts_with(['\n', '\r']);
    (len > 0 && last).then_some(len + 1)
}

/// The tags of a text.
pub(crate) fn tags_in(text: &str) -> Vec<Range<usize>> {
    let starts = text.match_indices('<').map(|(at, _)| at);
    let named = starts.filter(|at| text[at + 1..].trim_start_matches('/').starts_with(|c: char| c.is_ascii_alphabetic()));
    named.filter_map(|at| Some(at..at + text[at..].find('>')? + 1)).collect()
}

fn tag_colors(tag: &str) -> Vec<(Range<usize>, HighlightKind)> {
    let name = tag.find(|c: char| c.is_ascii_alphanumeric()).unwrap_or(0);
    let end = name + tag_name(tag).len();
    let mut out = vec![(0..name, HighlightKind::HtmlTag), (name..end, HighlightKind::Operator), (tag.len() - 1..tag.len(), HighlightKind::HtmlTag)];
    let mut at = end;
    while let Some(ch) = tag[at..tag.len() - 1].chars().next() {
        let rest = &tag[at..tag.len() - 1];
        let (len, kind) = match ch {
            '"' | '\'' => (rest[1..].find(ch).map_or(rest.len(), |end| end + 2), Some(HighlightKind::String)),
            _ if ch.is_alphabetic() => (rest.find(|c: char| !c.is_alphanumeric() && c != '-').unwrap_or(rest.len()), Some(HighlightKind::Function)),
            _ => (ch.len_utf8(), None),
        };
        out.extend(kind.map(|kind| (at..at + len, kind)));
        at += len;
    }
    out
}

/// The text inside an element of HTML, where Markdown means nothing.
pub(crate) fn analyze_html(source: &str) -> SyntaxAnalysis {
    let lines = compute_line_offsets(source);
    let empty = SyntaxAnalysis {
        line_spans: vec![Vec::new(); lines.len()],
        line_marks: vec![Vec::new(); lines.len()],
        line_links: vec![Vec::new(); lines.len()],
        ..SyntaxAnalysis::default()
    };
    let mut analysis = empty;
    let mut inline = Inline::new(source, &lines, &mut analysis);
    inline.tags = tags_in(source);
    inline.html();
    analysis
}

pub(crate) fn tag_name(tag: &str) -> &str {
    let name = tag.trim_start_matches(['<', '/']);
    &name[..name.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(name.len())]
}

/// The value of an attribute of a tag.
pub(crate) fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(&format!(" {name}="))?;
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    match quote {
        Some(quote) => rest[1..].split(quote).next(),
        None => rest.split([' ', '>']).next(),
    }
}

/// The value of a property in the `style` of a tag.
pub(crate) fn style_of<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let pairs = attribute(tag, "style")?.split(';').filter_map(|pair| pair.split_once(':'));
    pairs.map(|(known, value)| (known.trim(), value.trim())).find(|(known, _)| *known == name).map(|(_, value)| value)
}

fn element(tag: &str) -> (Html, Option<LinkTarget>) {
    let color = style_of(tag, "color").or(attribute(tag, "color")).and_then(crate::math::color);
    let kind = match tag_name(tag).to_ascii_lowercase().as_str() {
        "b" | "strong" => Html::Bold,
        "i" | "em" | "cite" | "var" => Html::Italic,
        "u" | "ins" => Html::Underline,
        "s" | "del" | "strike" => Html::Strike,
        "mark" => Html::Mark,
        "kbd" => Html::Key,
        "code" | "samp" | "tt" => Html::Code,
        "sub" => Html::Sub,
        "sup" => Html::Sup,
        "small" => Html::Small,
        "big" => Html::Big,
        "q" => Html::Quote,
        "a" => {
            let url = attribute(tag, "href").filter(|url| is_url(url));
            return (Html::Link, url.map(|url| LinkTarget::Url(url.to_owned())));
        }
        _ => color.map_or(Html::Plain, Html::Color),
    };
    (kind, None)
}

fn is_url(target: &str) -> bool {
    target.contains("://") || target.starts_with("mailto:")
}

fn compute_line_offsets(source: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for raw in source.split('\n') {
        let trimmed = raw.strip_suffix('\r').unwrap_or(raw);
        lines.push((offset, trimmed));
        offset += raw.len() + 1;
    }
    if lines.is_empty() {
        lines.push((0, ""));
    }
    lines
}

/// The type and what follows it in the first line of a callout, without its `>`.
pub(crate) fn callout_head(line: &str) -> Option<(&str, &str)> {
    let (kind, rest) = line.strip_prefix("[!")?.split_once(']')?;
    (!kind.is_empty()).then_some((kind, rest))
}

/// Definitions of footnotes, with the empty lines after them.
fn mark_footnotes(lines: &[(usize, &str)], analysis: &mut SyntaxAnalysis) {
    let mut inside = false;
    for (row, &(start, line)) in lines.iter().enumerate() {
        let label = line.strip_prefix("[^").and_then(|rest| Some(rest.find("]:")? + 2));
        inside = label.is_some() || (inside && (line.is_empty() || line.starts_with("    ") || line.starts_with('\t')));
        if !inside || analysis.line_kinds[row] != LineBlockKind::Normal {
            continue;
        }
        analysis.line_kinds[row] = LineBlockKind::Footnote;
        // What follows a definition is indented, but it is not code.
        let indent = line.len() - line.trim_start().len();
        analysis.line_spans[row].retain(|span| indent == 0 || span.kind != HighlightKind::InlineCode || span.range.start > indent);
        if let Some(end) = label {
            let owner = start..start + end + 2;
            analysis.line_marks[row].extend([0..2, end..end + 2].map(|range| Mark { range, owner: owner.clone() }));
            analysis.line_spans[row].retain(|span| span.range.start > end);
            analysis.line_spans[row].push(HighlightSpan { range: 0..end + 2, kind: HighlightKind::Footnote });
            analysis.line_spans[row].extend([0..2, end..end + 2].map(|range| HighlightSpan { range, kind: HighlightKind::Punctuation }));
        }
    }
}

/// Formulas between lines with `$$`; what other marks they hold is part of them.
fn mark_formulas(source: &str, lines: &[(usize, &str)], analysis: &mut SyntaxAnalysis) {
    let code = |kind: LineBlockKind| matches!(kind, LineBlockKind::CodeFence | LineBlockKind::CodeBody);
    let mut row = 0;
    while row < lines.len() {
        let (start, line) = lines[row];
        let alone = line.strip_prefix("$$").and_then(|rest| rest.trim_end().strip_suffix("$$")).filter(|inside| !inside.trim().is_empty() && !inside.contains("$$"));
        if let Some(inside) = alone.filter(|_| !code(analysis.line_kinds[row])) {
            analysis.blocks.push(Block { lines: row..row + 1, kind: BlockKind::Math(inside.to_owned()) });
        }
        let opens = line.trim_start().strip_prefix("$$").filter(|rest| !rest.contains("$$") && !code(analysis.line_kinds[row]));
        if opens.is_none() {
            row += 1;
            continue;
        }
        let Some(end) = (row + 1..lines.len()).find(|row| lines[*row].1.contains("$$")) else {
            let from = start + line.len() - line.trim_start().len();
            clear(analysis, row..=lines.len() - 1);
            push_doc_span(lines, &mut analysis.line_spans, from..source.len(), HighlightKind::OpenFormula);
            for (part, kind) in crate::math::colors(&source[from..]) {
                push_doc_span(lines, &mut analysis.line_spans, from + part.start..from + part.end, kind);
            }
            return;
        };
        let stop = lines[end].0 + lines[end].1.find("$$").unwrap_or(0) + 2;
        let from = start + line.len() - line.trim_start().len();
        clear(analysis, row..=end);
        push_doc_span(lines, &mut analysis.line_spans, from..stop, HighlightKind::Formula(true));
        for (part, kind) in crate::math::colors(&source[from..stop]) {
            push_doc_span(lines, &mut analysis.line_spans, from + part.start..from + part.end, kind);
        }
        let text = crate::math::one_line(&source[from + 2..stop - 2]);
        analysis.blocks.push(Block { lines: row..end + 1, kind: BlockKind::Math(text) });
        row = end + 1;
    }
}

/// Leaves some lines as plain text.
fn clear(analysis: &mut SyntaxAnalysis, rows: std::ops::RangeInclusive<usize>) {
    analysis.blocks.retain(|block| block.lines.end <= *rows.start() || block.lines.start > *rows.end());
    analysis.headings.retain(|heading| !rows.contains(&heading.line));
    for row in rows {
        analysis.line_kinds[row] = LineBlockKind::Normal;
        analysis.line_levels[row] = 0;
        analysis.line_spans[row].clear();
        analysis.line_marks[row].clear();
        analysis.line_links[row].clear();
    }
}

/// The first lines, up to `end`, are the properties; `bad` is where they stop being valid.
pub(crate) fn mark_header(source: &str, end: usize, bad: Option<usize>, analysis: &mut SyntaxAnalysis) {
    let rows = source[..end].lines().count();
    if rows == 0 {
        return;
    }
    clear(analysis, 0..=rows - 1);
    analysis.line_kinds[..rows].fill(LineBlockKind::Header(bad.is_some()));
    if let Some(at) = bad {
        let len = source[at..].chars().next().map_or(0, char::len_utf8);
        push_doc_span(&compute_line_offsets(source), &mut analysis.line_spans, at..at + len, HighlightKind::BadHeader);
    }
}

/// What goes between two `%%` or in `<!-- -->`, or from the last one to the end of the note.
fn mark_comments(source: &str, lines: &[(usize, &str)], analysis: &mut SyntaxAnalysis) {
    use LineBlockKind::{Blockquote, CodeBody, CodeFence};
    let mut from = None;
    let mut found: Vec<Range<usize>> = Vec::new();
    for (row, (start, line)) in lines.iter().enumerate() {
        if matches!(analysis.line_kinds[row], CodeFence | CodeBody) {
            continue;
        }
        let tokens = ["%%", "<!--", "-->"].into_iter().flat_map(|token| line.match_indices(token));
        let mut tokens: Vec<_> = tokens.collect();
        tokens.sort_unstable();
        for (at, token) in tokens {
            let literal = |span: &HighlightSpan| {
                matches!(span.kind, HighlightKind::InlineCode | HighlightKind::Formula(_) | HighlightKind::OpenFormula) && span.range.contains(&at)
            };
            if !analysis.line_spans[row].iter().any(literal) {
                match from {
                    Some((from_at, close)) if close == token => {
                        found.push(from_at..start + at + token.len());
                        from = None;
                    }
                    None if token != "-->" => from = Some((start + at, if token == "%%" { "%%" } else { "-->" })),
                    _ => {}
                }
            }
        }
    }
    found.extend(from.map(|(from, _)| from..source.len()));
    let blocks = crate::comments::comment_ranges(source);
    analysis.headings.retain(|heading| !blocks.iter().any(|block| block.contains(&lines[heading.line].0)));
    for (row, range) in found.into_iter().flat_map(|range| split_lines(lines, range)) {
        if !matches!(analysis.line_kinds[row], CodeFence | CodeBody | Blockquote) {
            // Under what the other marks say.
            analysis.line_spans[row].insert(0, HighlightSpan { range, kind: HighlightKind::Comment });
        }
    }
}

/// The part of `range` in each line, in bytes of the line.
fn split_lines<'a>(lines: &'a [(usize, &'a str)], range: Range<usize>) -> impl Iterator<Item = (usize, Range<usize>)> + 'a {
    let first = lines.partition_point(|(start, _)| *start <= range.start).saturating_sub(1);
    let rows = lines.iter().enumerate().skip(first).take_while({
        let end = range.end;
        move |(_, (start, _))| *start < end
    });
    rows.filter_map(move |(row, (start, line))| {
        let part = range.start.saturating_sub(*start)..(range.end - start).min(line.len());
        (part.start < part.end && line.get(part.clone()).is_some()).then_some((row, part))
    })
}

fn push_doc_span(
    lines: &[(usize, &str)],
    line_spans: &mut [Vec<HighlightSpan>],
    doc_range: Range<usize>,
    kind: HighlightKind,
) {
    for (line, range) in split_lines(lines, doc_range) {
        line_spans[line].push(HighlightSpan { range, kind });
    }
}

fn dedup_preserve_order(items: &mut Vec<String>) {
    let mut seen = Vec::new();
    items.retain(|item| {
        if seen.contains(item) {
            false
        } else {
            seen.push(item.clone());
            true
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text between marks that are not hidden, by kind.
    fn seen(source: &str, kind: HighlightKind) -> Vec<String> {
        let analysis = analyze_markdown(source);
        let lines = source.split('\n').enumerate();
        lines.flat_map(|(row, line)| analysis.line_spans[row].iter().filter(|span| span.kind == kind).map(|span| line[span.range.clone()].to_owned())).collect()
    }

    #[test]
    fn marks_left_open_reach_the_end() {
        use HighlightKind::*;
        assert_eq!(seen("a **b c\nd\n\ne", Bold), ["**b c", "d"]);
        assert_eq!(seen("a **b** c** d **e", Bold), ["**b**", "**e"]);
        assert_eq!(seen("- a *b\n- c", Italic), ["*b"]);
        assert_eq!(seen("a ***b", Italic), ["***b"]);
        for plain in ["a ** b", "a_b", "x*.y", "b**, c", "a \\*b", "`**b`", "a == b", "a **"] {
            assert!([Bold, Italic, Highlight].iter().all(|kind| seen(plain, *kind).is_empty()), "{plain}");
        }
        assert_eq!(seen("a `b **c\nd", InlineCode), ["`b **c"]);
        assert_eq!(seen("a [[b c ^id", BareLink), ["b c "]);
        assert_eq!(seen("a [x] y [z", BareLink), ["x", "z"]);
        assert_eq!(seen("- [/] y\n\n> [!note] x\n\n[^1] [w](u) [[n]]", BareLink), [""; 0]);
        assert_eq!(seen("a [t](u b", Link), ["t"]);
    }

    #[test]
    fn comments_cross_lines() {
        let source = "a %%b\n\n- c\n\n`%%`\n\nd%% e %%f";
        assert_eq!(seen(source, HighlightKind::Comment), ["%%b", "- c", "`%%`", "%%f", "d%%"]);
        assert_eq!(seen("a\n\n$$\nx %%\n# b", HighlightKind::OpenFormula), ["$$", "x %%", "# b"]);
    }

    #[test]
    fn a_formula_alone_in_its_line_is_a_block() {
        let blocks = |source: &str| {
            let found = analyze_markdown(source).blocks.into_iter();
            found.filter_map(|block| if let BlockKind::Math(text) = block.kind { Some((block.lines, text)) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(blocks("a\n$$x$$ \nb\n\n$$\ny\n$$"), [(1..2, "x".to_owned()), (4..7, " y".to_owned())]);
        for plain in ["a $$x$$", "$$x$$ b", "$$x$$ $$y$$", "$$$$", "$$ $$", "```\n$$x$$\n```"] {
            assert_eq!(blocks(plain), [], "{plain}");
        }
    }

    #[test]
    fn a_block_id_ends_its_line() {
        let found = ["^aa", "^b-1\nx", "^aa ^bb", "^aa ", "^a_b", "^", "x"].map(block_id);
        assert_eq!(found, [Some(3), Some(4), None, None, None, None, None]);
    }

    #[test]
    fn tree_sitter_parses_markdown_headings_inline_code_wikilinks_tags_and_rust() {
        let md = "\
# Título Principal

Texto con **negrita**, *cursiva*, `codigo()` y [[Nota Enlazada]].

Etiqueta #rustdian y #notas/diarias.

```rust
fn main() {
    let x = 42;
}
```
";
        let analysis = analyze_markdown(md);
        assert_eq!(analysis.line_kinds[0], LineBlockKind::Heading(1));
        assert_eq!(analysis.headings.len(), 1);
        assert_eq!(analysis.headings[0].text, "Título Principal");
        assert_eq!(analysis.outgoing_links, vec!["Nota Enlazada"]);
        assert_eq!(analysis.tags, vec!["#rustdian", "#notas/diarias"]);

        // Debe haber spans de bold, italic, inline code y wikilink en la línea 2
        let l2 = &analysis.line_spans[2];
        assert!(l2.iter().any(|s| s.kind == HighlightKind::Bold));
        assert!(l2.iter().any(|s| s.kind == HighlightKind::Italic));
        assert!(l2.iter().any(|s| s.kind == HighlightKind::InlineCode));
        assert!(l2.iter().any(|s| s.kind == HighlightKind::WikiLink));

        // Lo que se oculta, y el elemento que lo hace reaparecer.
        let marks = |row: usize| -> Vec<&str> {
            let line = md.lines().nth(row).unwrap();
            analysis.line_marks[row].iter().map(|mark| &line[mark.range.clone()]).collect()
        };
        assert_eq!(marks(2).concat(), "******``[[]]");
        assert!(analysis.line_marks[2].iter().all(|mark| mark.owner.len() > mark.range.len()));

        // Bloque Rust: línea 7 (`fn main() {`) debe tener Keyword (`fn`)
        assert_eq!(analysis.line_kinds[6], LineBlockKind::CodeFence);
        assert_eq!(analysis.line_kinds[7], LineBlockKind::CodeBody);
        assert!(
            analysis.line_spans[7]
                .iter()
                .any(|s| s.kind == HighlightKind::Keyword)
        );
    }

    #[test]
    fn hidden_marks_leave_the_visible_text() {
        let shown = |line: &str| {
            let analysis = analyze_markdown(line);
            let mut shown = line.to_owned();
            let mut marks = analysis.line_marks[0].clone();
            marks.sort_by_key(|mark| std::cmp::Reverse(mark.range.start));
            for mark in marks {
                shown.replace_range(mark.range, "");
            }
            shown
        };
        for (line, expected) in [
            ("a ~~b~~ ~c~ ==d== ***e***", "a b ~c~ d e"),
            ("[[Nota|alias]] [[Nota#x]] [[#x]] `[[no]]`", "alias Nota#x x [[no]]"),
            ("[web](https://a.b) <https://c.d> \\*x\\*", "web https://c.d *x*"),
            ("%%c%% nota[^1] fin", "%%c%% nota[^1] fin"),
            ("[^1]: pie", "1 pie"),
            ("ñ **á** ==ü==", "ñ á ü"),
        ] {
            assert_eq!(shown(line), expected, "{line}");
        }
    }

    #[test]
    fn blocks_and_levels() {
        let md = "- a\n\t- b\n\n> [!note] x\n> y\n\n```rs\nz\n```\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\nT\n===\n";
        let analysis = analyze_markdown(md);
        assert_eq!(analysis.line_levels[..2], [1, 2]);
        let lines: Vec<_> = analysis.blocks.iter().map(|block| block.lines.clone()).collect();
        assert_eq!(lines, [3..5, 6..9, 10..13]);
        assert_eq!(analysis.line_kinds[14..16], [LineBlockKind::Heading(1), LineBlockKind::Underline]);
    }
}
