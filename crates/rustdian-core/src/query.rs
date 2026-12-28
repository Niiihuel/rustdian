//! Obsidian's search language over the notes already in memory (spec de la Fase 4, "Búsqueda").

use std::cmp::Ordering;
use std::ops::Range;
use std::path::PathBuf;

use regex::{Regex, RegexBuilder};

use crate::knowledge::{Frontmatter, KnowledgeIndex, PropertyValue, inline_tags, is_board, note_blocks, parse_frontmatter};

/// A search as typed, ready to run.
#[derive(Debug, Clone, Default)]
pub struct Query {
    root: Option<Node>,
    pub error: Option<String>,
}

/// One line of "Explicar término de búsqueda" and those it groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explanation {
    pub text: String,
    pub children: Vec<Explanation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFileResult {
    pub path: PathBuf,
    /// The note's name, or its path when that is what matched.
    pub title: String,
    pub title_marks: Vec<Range<usize>>,
    /// Matching properties, as `key: value`.
    pub properties: Vec<String>,
    /// Matches in the note's text, in order.
    pub hits: Vec<Range<usize>>,
    /// Number shown next to the note. The total also counts matches in its name.
    pub count: usize,
    pub total: usize,
}

#[derive(Debug, Clone)]
enum Node {
    /// `None` is an empty text: `""` is everywhere and a bare `file:` nowhere.
    Find { find: Option<Regex>, exact: bool, text: String },
    Regex { find: Regex, text: String },
    And(Vec<Node>),
    Or(Vec<Node>),
    Not(Box<Node>),
    In(Scope, Box<Node>),
    Case(bool, Box<Node>),
    Tag(String),
    Property(Box<Node>, Option<Box<Node>>),
    Compare(Ordering, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    File,
    Path,
    Content,
    Line,
    Block,
    Section,
    Task(Option<bool>),
}

const SCOPES: [(&str, Scope, &str); 9] = [
    ("file", Scope::File, "Coincide con el nombre de archivo:"),
    ("path", Scope::Path, "Coincide con la ruta de archivo:"),
    ("content", Scope::Content, "Coincide con el contenido del archivo:"),
    ("line", Scope::Line, "Coincide con la línea:"),
    ("block", Scope::Block, "Coincide con el bloque:"),
    ("section", Scope::Section, "Coincide con la sección:"),
    ("task", Scope::Task(None), "Coincide con la tarea:"),
    ("task-todo", Scope::Task(Some(false)), "Coincide con la tarea (por hacer):"),
    ("task-done", Scope::Task(Some(true)), "Coincide con la tarea (hecha):"),
];

struct Parser<'a> {
    rest: &'a str,
    match_case: bool,
    in_property: bool,
}

impl<'a> Parser<'a> {
    fn any(&mut self) -> Result<Option<Node>, String> {
        let mut options = Vec::new();
        loop {
            options.extend(self.all()?);
            match self.keyword_or() {
                Some(rest) => self.rest = rest,
                None => break,
            }
        }
        Ok(group(options, Node::Or))
    }

    fn keyword_or(&self) -> Option<&'a str> {
        let rest = self.rest.strip_prefix("OR")?;
        rest.is_empty().then_some(rest).or_else(|| rest.starts_with([' ', '(', ')']).then_some(rest))
    }

    fn all(&mut self) -> Result<Option<Node>, String> {
        let mut terms = Vec::new();
        loop {
            self.rest = self.rest.trim_start();
            let closes = self.in_property && self.rest.starts_with([']', ':']);
            if self.rest.is_empty() || self.rest.starts_with(')') || closes || self.keyword_or().is_some() {
                return Ok(group(terms, Node::And));
            }
            terms.push(self.term()?);
        }
    }

    fn term(&mut self) -> Result<Node, String> {
        self.rest = self.rest.trim_start();
        if let Some(rest) = self.rest.strip_prefix('-') {
            self.rest = rest;
            return Ok(Node::Not(Box::new(self.term()?)));
        }
        if let Some(rest) = self.rest.strip_prefix('(') {
            self.rest = rest;
            let inside = self.any()?;
            self.rest = self.rest.strip_prefix(')').unwrap_or(self.rest);
            return Ok(inside.unwrap_or_else(|| self.find(String::new(), false)));
        }
        if let Some(rest) = self.rest.strip_prefix('"') {
            let (text, rest) = until(rest, '"').unwrap_or((rest, ""));
            self.rest = rest;
            return Ok(self.find(text.replace("\\\"", "\""), true));
        }
        if let Some((text, rest)) = self.rest.strip_prefix('/').and_then(|rest| until(rest, '/')) {
            self.rest = rest;
            let find = RegexBuilder::new(text).case_insensitive(!self.match_case).multi_line(true).build();
            let find = find.map_err(|error| format!("La expresión regular /{text}/ no es válida: {error}"))?;
            return Ok(Node::Regex { find, text: text.into() });
        }
        if let Some(rest) = self.rest.strip_prefix('[') {
            if self.in_property {
                return Err("Una propiedad no puede ir dentro de otra propiedad.".into());
            }
            self.rest = rest;
            self.in_property = true;
            let key = self.any()?.unwrap_or_else(|| self.find(String::new(), true));
            let value = match self.rest.strip_prefix(':') {
                Some(rest) => {
                    self.rest = rest.trim_start();
                    self.value()?
                }
                None => None,
            };
            self.in_property = false;
            self.rest = self.rest.strip_prefix(']').unwrap_or(self.rest);
            return Ok(Node::Property(Box::new(key), value.map(Box::new)));
        }
        if let Some((name, rest)) = self.rest.split_once(':').filter(|_| !self.in_property) {
            if name == "tag" {
                self.rest = rest.trim_start();
                let tag = self.word().trim_start_matches('#').to_lowercase();
                return Ok(Node::Tag(tag));
            }
            if let Some((_, scope, _)) = SCOPES.iter().find(|(known, ..)| *known == name) {
                self.rest = rest;
                return Ok(Node::In(*scope, Box::new(self.argument()?)));
            }
            if name == "match-case" || name == "ignore-case" {
                self.rest = rest;
                let outer = std::mem::replace(&mut self.match_case, name == "match-case");
                let inside = self.argument();
                let node = Node::Case(self.match_case, Box::new(inside?));
                self.match_case = outer;
                return Ok(node);
            }
        }
        let word = self.word().to_owned();
        Ok(self.find(word, false))
    }

    fn argument(&mut self) -> Result<Node, String> {
        self.rest = self.rest.trim_start();
        if self.rest.is_empty() || self.rest.starts_with(')') {
            return Ok(self.find(String::new(), false));
        }
        self.term()
    }

    fn value(&mut self) -> Result<Option<Node>, String> {
        for (sign, order) in [('>', Ordering::Greater), ('<', Ordering::Less)] {
            if let Some(rest) = self.rest.strip_prefix(sign) {
                self.rest = rest.trim_start();
                return Ok(Some(Node::Compare(order, self.word().into())));
            }
        }
        // Dates and times have colons of their own.
        let (inside, after) = self.rest.split_at(self.rest.find(']').unwrap_or(self.rest.len()));
        let mut inner = Parser { rest: inside, match_case: self.match_case, in_property: false };
        let value = inner.any()?;
        self.rest = after;
        Ok(value)
    }

    fn word(&mut self) -> &'a str {
        let end = |c: char| c.is_whitespace() || c == ')' || self.in_property && matches!(c, ':' | ']');
        // A term always moves forward, whatever it starts with.
        let first = self.rest.chars().next().map_or(0, char::len_utf8);
        let end = self.rest[first..].find(end).map_or(self.rest.len(), |at| at + first);
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }

    fn find(&self, text: String, exact: bool) -> Node {
        let find = (!text.is_empty())
            .then(|| RegexBuilder::new(&regex::escape(&text)).case_insensitive(!self.match_case).build().ok())
            .flatten();
        Node::Find { find, exact, text }
    }
}

/// Text up to an unescaped `close`, and what follows it.
fn until(text: &str, close: char) -> Option<(&str, &str)> {
    let mut escaped = false;
    let end = text.find(|c| {
        let ends = c == close && !escaped;
        escaped = c == '\\' && !escaped;
        ends
    })?;
    Some((&text[..end], &text[end + close.len_utf8()..]))
}

fn group(mut nodes: Vec<Node>, many: fn(Vec<Node>) -> Node) -> Option<Node> {
    if nodes.len() > 1 { Some(many(nodes)) } else { nodes.pop() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Name,
    Path,
    Text,
    /// A property key or value: whether it matches is all that matters.
    Property,
}

/// A stretch of text to look in; `base` is where it starts in its place.
#[derive(Clone, Copy)]
struct Area<'a> {
    place: Place,
    text: &'a str,
    base: usize,
}

#[derive(Default)]
struct Found {
    marks: Vec<(Place, Range<usize>)>,
    properties: Vec<String>,
}

impl Found {
    fn join(mut self, other: Self) -> Self {
        self.marks.extend(other.marks);
        self.properties.extend(other.properties);
        self
    }
}

struct Note<'a> {
    text: &'a str,
    frontmatter: Option<Frontmatter>,
}

impl Query {
    pub fn parse(text: &str, match_case: bool) -> Self {
        let mut parser = Parser { rest: text, match_case, in_property: false };
        let mut terms = Vec::new();
        loop {
            match parser.any() {
                Ok(term) => terms.extend(term),
                Err(error) => return Self { root: None, error: Some(error) },
            }
            // Only a stray `)` stops the parser early.
            match parser.rest.strip_prefix(')') {
                Some(rest) => parser.rest = rest,
                None => return Self { root: group(terms, Node::And), error: None },
            }
        }
    }

    /// Notes and attachments that match, in no particular order.
    pub fn search(&self, index: &KnowledgeIndex) -> Vec<SearchFileResult> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        let files = index.notes().chain(index.attachments()).filter(|file| !index.hides(file));
        files
            .filter_map(|file| {
                let text = index.searchable_text(&file.path).unwrap_or_default();
                let relative = file.relative_path.to_string_lossy();
                let mut result = search_note(root, &relative, text)?;
                result.path = file.path.clone();
                // What the cards of a canvas say is shown and not counted.
                if is_board(&file.path) {
                    result.count -= result.hits.len();
                    result.total -= result.hits.len();
                }
                Some(result)
            })
            .collect()
    }

    /// Nothing to look for: the text is empty or has a mistake.
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    pub fn matches_note(&self, relative: &str, text: &str) -> bool {
        self.root.as_ref().is_none_or(|root| search_note(root, relative, text).is_some())
    }

    /// Whether a tag, written with its `#`, matches. Operators that are not about tags do not count.
    pub fn matches_tag(&self, tag: &str) -> bool {
        self.root.as_ref().and_then(|root| root.names(tag, None)).unwrap_or(true)
    }

    /// The same for a file known only by its path.
    pub fn matches_path(&self, relative: &str) -> bool {
        let name = &relative[relative.rfind(['/', '\\']).map_or(0, |at| at + 1)..];
        self.root.as_ref().and_then(|root| root.names(name, Some(relative))).unwrap_or(true)
    }

    pub fn explain(&self) -> Option<Explanation> {
        match (&self.root, &self.error) {
            (_, Some(error)) => Some(Explanation { text: error.clone(), children: Vec::new() }),
            (Some(root), None) => Some(root.explain()),
            _ => None,
        }
    }
}

fn is_tag(tag: &str, wanted: &str) -> bool {
    let tag = tag.trim_start_matches('#').to_lowercase();
    !wanted.is_empty() && (tag == wanted || tag.strip_prefix(wanted).is_some_and(|rest| rest.starts_with('/')))
}

fn search_note(root: &Node, relative: &str, text: &str) -> Option<SearchFileResult> {
    let name = &relative[relative.rfind(['/', '\\']).map_or(0, |at| at + 1)..];
    let note = Note { text, frontmatter: parse_frontmatter(text).ok().flatten() };
    let areas = [
        Area { place: Place::Name, text: name, base: 0 },
        Area { place: Place::Text, text, base: 0 },
    ];
    let mut found = root.look(&areas, relative, &note)?;
    found.marks.sort_by_key(|(_, range)| (range.start, range.end));
    let marks = |place| {
        let mut marks: Vec<_> = found.marks.iter().filter(|mark| mark.0 == place).map(|mark| mark.1.clone()).collect();
        marks.dedup();
        marks
    };
    let (in_name, in_path, hits) = (marks(Place::Name), marks(Place::Path), marks(Place::Text));
    found.properties.dedup();
    let stem = name.strip_suffix(".md").unwrap_or(name);
    let title = match (in_path.is_empty(), in_name.iter().any(|mark| mark.end > stem.len())) {
        (false, _) => relative,
        (true, true) => name,
        _ => stem,
    };
    let count = hits.len() + found.properties.len() + in_path.len();
    Some(SearchFileResult {
        path: PathBuf::new(),
        title: title.to_owned(),
        total: count + in_name.len(),
        title_marks: if in_path.is_empty() { in_name } else { in_path },
        properties: found.properties,
        hits,
        count,
    })
}

impl Node {
    /// `None` when this says nothing about a bare name; `path` is missing for tags.
    fn names(&self, text: &str, path: Option<&str>) -> Option<bool> {
        match self {
            Self::Find { find: Some(find), .. } | Self::Regex { find, .. } => Some(find.is_match(text)),
            Self::Find { find: None, exact, .. } => Some(*exact),
            Self::And(nodes) => nodes.iter().filter_map(|node| node.names(text, path)).reduce(|a, b| a && b),
            Self::Or(nodes) => nodes.iter().filter_map(|node| node.names(text, path)).reduce(|a, b| a || b),
            Self::Not(node) => node.names(text, path).map(|matches| !matches),
            Self::Case(_, node) => node.names(text, path),
            Self::In(Scope::File, node) => path.and_then(|_| node.names(text, path)),
            Self::In(Scope::Path, node) => path.and_then(|path| node.names(path, Some(path))),
            Self::Tag(tag) => path.is_none().then(|| is_tag(text, tag)),
            Self::In(..) | Self::Property(..) | Self::Compare(..) => None,
        }
    }

    /// What matches in `areas`, or `None` if this does not hold there.
    fn look(&self, areas: &[Area], relative: &str, note: &Note) -> Option<Found> {
        let all = |find: &Regex| {
            let mut found = Found::default();
            for area in areas {
                let marks = find.find_iter(area.text).filter(|mark| !mark.is_empty());
                found.marks.extend(marks.map(|mark| (area.place, area.base + mark.start()..area.base + mark.end())));
            }
            (!found.marks.is_empty()).then_some(found)
        };
        match self {
            Self::Find { find: Some(find), .. } | Self::Regex { find, .. } => all(find),
            Self::Find { find: None, exact, .. } => exact.then(Found::default),
            Self::And(nodes) => nodes.iter().try_fold(Found::default(), |found, node| {
                Some(found.join(node.look(areas, relative, note)?))
            }),
            Self::Or(nodes) => {
                nodes.iter().filter_map(|node| node.look(areas, relative, note)).reduce(Found::join)
            }
            Self::Not(node) => node.look(areas, relative, note).is_none().then(Found::default),
            Self::Case(_, node) => node.look(areas, relative, note),
            Self::In(scope, node) => {
                let whole = |place, text| node.look(&[Area { place, text, base: 0 }], relative, note);
                match scope {
                    Scope::File => whole(Place::Name, &relative[relative.rfind(['/', '\\']).map_or(0, |at| at + 1)..]),
                    Scope::Path => whole(Place::Path, relative),
                    Scope::Content => whole(Place::Text, note.text),
                    _ => scope
                        .pieces(note)
                        .into_iter()
                        .filter_map(|piece| {
                            let area = Area { place: Place::Text, text: &note.text[piece.clone()], base: piece.start };
                            let mut found = node.look(&[area], relative, note)?;
                            if found.marks.is_empty() && matches!(scope, Scope::Task(_)) {
                                found.marks.push((Place::Text, piece));
                            }
                            Some(found)
                        })
                        .reduce(Found::join),
                }
            }
            Self::Tag(tag) => note.tagged(tag),
            Self::Property(key, value) => {
                let mut found = Found::default();
                for property in note.frontmatter.iter().flat_map(|header| &header.properties) {
                    let holds = |node: &Node, texts: &[String]| {
                        let areas: Vec<_> = texts.iter().map(|text| Area { place: Place::Property, text, base: 0 }).collect();
                        node.look(&areas, relative, note).is_some()
                    };
                    let values = value_texts(&property.value);
                    if holds(key, std::slice::from_ref(&property.key)) && value.as_ref().is_none_or(|value| holds(value, &values)) {
                        found.properties.push(format!("{}: {}", property.key, values.join(" ")));
                    }
                }
                (!found.properties.is_empty()).then_some(found)
            }
            Self::Compare(order, limit) => {
                let holds = |text: &str| match (text.trim().parse::<f64>(), limit.parse::<f64>()) {
                    (Ok(value), Ok(limit)) => value.partial_cmp(&limit) == Some(*order),
                    // Dates compare as text.
                    _ => text.cmp(limit) == *order,
                };
                areas.iter().any(|area| holds(area.text)).then(Found::default)
            }
        }
    }

    fn explain(&self) -> Explanation {
        let leaf = |text: String| Explanation { text, children: Vec::new() };
        let over = |text: &str, nodes: &[&Node]| Explanation {
            text: text.into(),
            children: nodes.iter().map(|node| node.explain()).collect(),
        };
        match self {
            Self::Find { exact: true, text, .. } => leaf(format!("Contiene el texto exacto: \"{text}\"")),
            Self::Find { text, .. } => leaf(format!("Coincide con texto: \"{text}\"")),
            Self::Regex { text, .. } => leaf(format!("Coincide con la expresión regular: /{text}/")),
            Self::And(nodes) => over("Coincide con todo en:", &nodes.iter().collect::<Vec<_>>()),
            Self::Or(nodes) => over("Coincide con cualquiera de:", &nodes.iter().collect::<Vec<_>>()),
            Self::Not(node) => over("Excluye:", &[node]),
            Self::Case(true, node) => over("Coincide con mayúsculas y minúsculas", &[node]),
            Self::Case(false, node) => over("Ignorar mayúsculas y minúsculas", &[node]),
            Self::Tag(tag) => leaf(format!("Coincide con la etiqueta: #{tag}")),
            Self::Compare(Ordering::Greater, limit) => leaf(format!("Mayor que:{limit}")),
            Self::Compare(_, limit) => leaf(format!("Menor que:{limit}")),
            Self::In(scope, node) => {
                let text = SCOPES.iter().find(|(_, known, _)| known == scope).map_or("", |(.., text)| text);
                over(text, &[node])
            }
            Self::Property(key, value) => {
                let mut children = vec![over("Key:", &[key])];
                children.extend(value.iter().map(|value| over("Value:", &[value])));
                Explanation { text: "Contiene la propiedad:".into(), children }
            }
        }
    }
}

impl Scope {
    /// The lines, blocks, sections or tasks of a note.
    fn pieces(self, note: &Note) -> Vec<Range<usize>> {
        let body = note.frontmatter.as_ref().map_or(0, |header| header.span.end);
        let lines = |start: usize| {
            let mut at = start;
            note.text[start..].split_inclusive('\n').map(move |line| {
                let range = at..at + line.trim_end_matches(['\r', '\n']).len();
                at += line.len();
                range
            })
        };
        match self {
            Self::Line => lines(0).collect(),
            Self::Block => note_blocks(note.text).into_iter().map(|block| block.range).collect(),
            Self::Section => {
                let mut starts = vec![body];
                let blocks = note_blocks(note.text);
                starts.extend(blocks.iter().filter(|block| block.heading.is_some()).map(|block| block.range.start));
                starts.push(note.text.len());
                starts.windows(2).map(|pair| pair[0]..pair[1]).filter(|section| !section.is_empty()).collect()
            }
            Self::Task(done) => lines(body)
                .filter(|line| {
                    let line = note.text[line.clone()].trim_start_matches([' ', '\t', '>']);
                    let item = line.trim_start_matches(|c: char| c.is_ascii_digit() || "-*+.)".contains(c));
                    let mark = item.strip_prefix(" [").filter(|_| item.len() < line.len()).and_then(|rest| {
                        let mark = rest.chars().next()?;
                        rest[mark.len_utf8()..].starts_with(']').then_some(mark)
                    });
                    mark.is_some_and(|mark| done.is_none_or(|done| done != (mark == ' ')))
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl Note<'_> {
    /// The tag itself or one nested in it.
    fn tagged(&self, wanted: &str) -> Option<Found> {
        let same = |tag: &str| is_tag(tag, wanted);
        let mut found = Found::default();
        for property in self.frontmatter.iter().flat_map(|header| &header.properties) {
            let values = value_texts(&property.value);
            if matches!(property.key.to_lowercase().as_str(), "tags" | "tag") && values.iter().any(|tag| same(tag)) {
                found.properties.push(format!("{}: {}", property.key, values.join(" ")));
            }
        }
        let body = self.frontmatter.as_ref().map_or(0, |header| header.span.end);
        let mut tags = inline_tags(self.text);
        tags.retain(|tag| same(tag));
        for (at, _) in self.text[body..].match_indices('#') {
            let start = body + at;
            let name = &self.text[start + 1..];
            let name = &name[..name.find(|c: char| !c.is_alphanumeric() && !"_-/".contains(c)).unwrap_or(name.len())];
            let alone = !self.text[..start].ends_with(|c: char| !c.is_whitespace());
            if alone && tags.iter().any(|tag| tag.trim_start_matches('#') == name) {
                found.marks.push((Place::Text, start..start + 1 + name.len()));
            }
        }
        (!found.marks.is_empty() || !found.properties.is_empty()).then_some(found)
    }
}

fn value_texts(value: &PropertyValue) -> Vec<String> {
    let text = |value: &PropertyValue| match value {
        PropertyValue::String(text) => text.clone(),
        PropertyValue::Null => String::new(),
        other => serde_yaml_ng::to_string(other).unwrap_or_default().trim().to_owned(),
    };
    match value {
        PropertyValue::Sequence(items) => items.iter().map(text).collect(),
        other => vec![text(other)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The notes and the answers of the running original.
    const NOTES: [(&str, &str); 6] = [
        ("Beta.md", "# Beta\n\nVuelve a [[Inicio]] y va a [[Gamma]].\n"),
        ("Carpeta/Delta.md", "# Delta\n\n[[Beta]]\n"),
        ("Gamma.md", "# Gamma\n\nMenciona Inicio sin enlace. [[Carpeta/Delta]]\n"),
        ("Huerfana.md", "Nota suelta\n"),
        (
            "Inicio.md",
            "---\ntitle: Inicio\ntags: [demo, grafo]\nfecha: 2026-01-15\nhecho: true\nnumero: 42\n---\n# Inicio\n\nEnlace a [[Beta]] y a [[Gamma|alias de Gamma]] y a [[No existe]].\n\n- [ ] tarea\n- [x] hecha\n\n> cita\n\n`codigo` **negrita** *italica* #etiqueta\n",
        ),
        ("Borrador.md", ""),
    ];

    /// Total matches and `title count` of each note.
    fn run(query: &str) -> (usize, String) {
        let query = Query::parse(query, false);
        let found: Vec<_> = NOTES
            .iter()
            .filter_map(|(path, text)| search_note(query.root.as_ref()?, path, text))
            .collect();
        let notes: Vec<_> = found.iter().map(|note| format!("{} {}", note.title, note.count)).collect();
        (found.iter().map(|note| note.total).sum(), notes.join(", "))
    }

    #[test]
    fn answers_like_the_original() {
        for (query, total, notes) in [
            ("inicio", 5, "Beta 1, Gamma 1, Inicio 2"),
            ("inicio gamma", 10, "Beta 2, Gamma 2, Inicio 4"),
            ("ini gam -vuelve", 8, "Gamma 2, Inicio 4"),
            ("\"va a\"", 1, "Beta 1"),
            ("inicio OR nota", 6, "Beta 1, Gamma 1, Huerfana 1, Inicio 2"),
            ("inicio OR", 5, "Beta 1, Gamma 1, Inicio 2"),
            ("(inicio", 5, "Beta 1, Gamma 1, Inicio 2"),
            ("-inicio", 0, "Delta 0, Huerfana 0, Borrador 0"),
            ("- inicio", 0, "Delta 0, Huerfana 0, Borrador 0"),
            ("inicio -file:inicio", 2, "Beta 1, Gamma 1"),
            ("file:beta", 1, "Beta 0"),
            ("file: beta", 1, "Beta 0"),
            ("file:", 0, ""),
            ("file:/^B/", 2, "Beta 0, Borrador 0"),
            ("file:Inicio.md", 1, "Inicio.md 0"),
            ("path:carpeta", 1, "Carpeta/Delta.md 1"),
            ("content:beta", 3, "Beta 1, Delta 1, Inicio 1"),
            ("line:(vuelve gamma)", 2, "Beta 2"),
            ("line:inicio", 4, "Beta 1, Gamma 1, Inicio 2"),
            ("block:(inicio gamma)", 2, "Beta 2"),
            ("section:(inicio tarea)", 2, "Inicio 2"),
            ("section:enlace", 2, "Gamma 1, Inicio 1"),
            ("task:\"\"", 2, "Inicio 2"),
            ("task-todo:tarea", 1, "Inicio 1"),
            ("task-done:tarea", 0, ""),
            ("tag:demo", 1, "Inicio 1"),
            ("tag:#demo inicio", 4, "Inicio 3"),
            ("tag:etiqueta", 1, "Inicio 1"),
            ("tag:dem", 0, ""),
            ("/Ini.io/", 5, "Beta 1, Gamma 1, Inicio 2"),
            ("match-case:inicio", 0, ""),
            ("[tit]", 1, "Inicio 1"),
            ("[titl:x OR ini]", 1, "Inicio 1"),
            ("[\"title\":Inicio]", 1, "Inicio 1"),
            ("[tags:demo]", 1, "Inicio 1"),
            ("[hecho:true]", 1, "Inicio 1"),
            ("[numero:>40]", 1, "Inicio 1"),
            ("[numero:<40]", 0, ""),
            ("\"inicio\" gamma OR suelta", 11, "Beta 2, Gamma 2, Huerfana 1, Inicio 4"),
            ("beta or gamma", 0, ""),
            ("foo:bar", 0, ""),
            ("#etiqueta", 1, "Inicio 1"),
        ] {
            assert_eq!(run(query), (total, notes.into()), "{query}");
        }
    }

    #[test]
    fn names_answer_like_the_original() {
        let names = ["#demo", "#demo/sub", "#grafo", "demo.png", "x/demo.png", "foto.png"];
        for (query, expected) in [
            ("demo", "110110"),
            ("#demo", "110000"),
            ("tag:demo", "110111"),
            ("tag:#demo", "110111"),
            ("tag:dem", "000111"),
            ("-tag:demo", "001111"),
            ("path:Carpeta", "111000"),
            ("file:demo", "111110"),
            ("-demo", "001001"),
            ("tag:demo OR path:x", "110010"),
            ("content:demo", "111111"),
            ("[demo]", "111111"),
            ("/demo/", "110110"),
            ("-path:x", "111101"),
            ("(demo OR foto)", "110111"),
            ("tag:", "000111"),
            ("", "111111"),
        ] {
            let query_ = Query::parse(query, false);
            let matches = |name: &str| if name.starts_with('#') { query_.matches_tag(name) } else { query_.matches_path(name) };
            let got: String = names.iter().map(|name| if matches(name) { '1' } else { '0' }).collect();
            assert_eq!(got, expected, "{query}");
        }
        assert!(!Query::parse("carp", false).matches_path("carpeta/foto.png"));
        assert!(Query::parse("carp", false).matches_tag("#carpeta/x"));
    }

    #[test]
    fn mistakes_are_explained_and_never_hang() {
        assert!(Query::parse("/[/", false).error.is_some());
        assert!(Query::parse("[[Beta]]", false).error.is_some());
        for query in ["", ")", "))a", "(", "[", "[a", "[:", "-", "tag:", "\"", "/", "[a:]", "a)b", "()", "ñ:(é"] {
            let _ = Query::parse(query, true).explain();
        }
        let explained = Query::parse("inicio -tarea", false).explain().unwrap();
        assert_eq!(explained.text, "Coincide con todo en:");
        assert_eq!(explained.children[1].children[0].text, "Coincide con texto: \"tarea\"");
    }
}
