//! Colors of the code in a block (Fase 3 spec, §6.10). Obsidian colors it one way while editing and another one while reading.

use std::ops::Range;

use tree_sitter::{Node, Parser};

use crate::syntax::HighlightKind as Kind;

const MUTED: Kind = Kind::HtmlTag;

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Js,
    Rust,
    Python,
    Json,
    Toml,
    Css,
    Html,
}

/// What a node of the tree becomes.
enum Paint {
    /// One color for all of it; `None` is the color of plain code.
    Whole(Option<Kind>),
    /// Two colors, the second one from this byte.
    Split(usize, Option<Kind>, Option<Kind>),
    /// Its parts decide.
    Parts,
}

use Paint::{Parts, Split, Whole};

pub(crate) fn highlight(name: &str, code: &str, base: usize, reading: bool) -> Vec<(Range<usize>, Kind)> {
    let name = name.split(',').next().unwrap_or_default();
    let (lang, grammar) = match name.to_lowercase().as_str() {
        "rs" | "rust" => (Lang::Rust, tree_sitter_rust::LANGUAGE.into()),
        "ts" | "typescript" => (Lang::Js, tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "tsx" => (Lang::Js, tree_sitter_typescript::LANGUAGE_TSX.into()),
        "js" | "javascript" | "jsx" => (Lang::Js, tree_sitter_javascript::LANGUAGE.into()),
        "py" | "python" => (Lang::Python, tree_sitter_python::LANGUAGE.into()),
        "json" => (Lang::Json, tree_sitter_json::LANGUAGE.into()),
        "toml" => (Lang::Toml, tree_sitter_toml_ng::LANGUAGE.into()),
        "css" => (Lang::Css, tree_sitter_css::LANGUAGE.into()),
        "html" | "xml" => (Lang::Html, tree_sitter_html::LANGUAGE.into()),
        _ => return crate::words::highlight(name, code, base, reading),
    };
    let mut parser = Parser::new();
    if parser.set_language(&grammar).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(code, None) else { return Vec::new() };
    let mut out = Vec::new();
    walk(&Painter { lang, code, reading }, tree.root_node(), &mut |range, kind| out.push((base + range.start..base + range.end, kind)));
    out
}

fn walk(painter: &Painter, node: Node, paint: &mut dyn FnMut(Range<usize>, Kind)) {
    // Scripts and styles inside a page.
    if painter.lang == Lang::Html && node.kind() == "raw_text" {
        let lang = if node.parent().is_some_and(|parent| parent.kind() == "style_element") { "css" } else { "js" };
        for (range, kind) in highlight(lang, painter.text(node), node.start_byte(), painter.reading) {
            paint(range, kind);
        }
        return;
    }
    match painter.node(node) {
        Whole(kind) => {
            if let Some(kind) = kind {
                paint(node.byte_range(), kind);
            }
        }
        Split(at, first, second) => {
            let (start, middle, end) = (node.start_byte(), node.start_byte() + at, node.end_byte());
            for (range, kind) in [(start..middle, first), (middle..end, second)] {
                if let Some(kind) = kind {
                    paint(range, kind);
                }
            }
        }
        Parts => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                walk(painter, child, paint);
            }
        }
    }
}

struct Painter<'a> {
    lang: Lang,
    code: &'a str,
    reading: bool,
}

impl Painter<'_> {
    fn text(&self, node: Node) -> &str {
        &self.code[node.byte_range()]
    }

    fn node(&self, node: Node) -> Paint {
        let kind = node.kind();
        if kind.ends_with("comment") {
            return Whole(Some(Kind::Comment));
        }
        let own = match self.lang {
            Lang::Js => self.js(node, kind),
            Lang::Rust => self.rust(node, kind),
            Lang::Python => self.python(node, kind),
            Lang::Json => self.json(node, kind),
            Lang::Toml => self.toml(node, kind),
            Lang::Css => self.css(node, kind),
            Lang::Html => self.html(node, kind),
        };
        if let Some(own) = own {
            return own;
        }
        match node.child_count() {
            0 => Whole(self.sign(node)),
            _ => Parts,
        }
    }

    /// Words of the language and signs, which are the parts of a tree without a name.
    fn sign(&self, node: Node) -> Option<Kind> {
        if node.is_named() {
            return None;
        }
        let text = self.text(node);
        if text.starts_with(char::is_alphabetic) {
            return Some(Kind::Keyword);
        }
        if text.chars().all(|sign| "()[]{};,.:".contains(sign)) {
            return self.reading.then_some(MUTED);
        }
        Some(Kind::Operator)
    }

    fn pick(&self, live: Option<Kind>, reading: Option<Kind>) -> Option<Paint> {
        Some(Whole(if self.reading { reading } else { live }))
    }

    fn js(&self, node: Node, kind: &str) -> Option<Paint> {
        let parent = node.parent()?;
        let is = |name: &str| parent.child_by_field_name(name) == Some(node);
        match kind {
            "this" | "super" => self.pick(Some(Kind::Keyword), Some(Kind::Keyword)),
            "true" | "false" => self.pick(None, Some(Kind::Value)),
            "null" | "undefined" => self.pick(None, Some(Kind::Keyword)),
            "number" => self.pick(Some(Kind::Value), Some(Kind::Value)),
            "regex" => self.pick(Some(Kind::String), Some(Kind::Regex)),
            "string" if parent.kind() == "pair" && is("key") => self.pick(Some(Kind::Function), Some(Kind::Property)),
            "string" | "string_fragment" | "`" => self.pick(Some(Kind::String), Some(Kind::String)),
            "${" | "}" if parent.kind() == "template_substitution" => self.pick(Some(Kind::String), Some(MUTED)),
            ":" => self.pick(None, Some(Kind::Operator)),
            "..." => self.pick(Some(Kind::Comment), Some(Kind::Operator)),
            "*" if parent.kind().starts_with("generator_function") => self.pick(Some(Kind::Keyword), Some(Kind::Operator)),
            "static" => self.pick(Some(Kind::Function), Some(Kind::Keyword)),
            "?." | "optional_chain" => self.pick(None, Some(Kind::Operator)),
            "statement_identifier" => self.pick(Some(Kind::Property), None),
            "predefined_type" if self.text(node) == "void" => self.pick(Some(Kind::Keyword), Some(Kind::Keyword)),
            "predefined_type" => self.pick(Some(Kind::Function), Some(Kind::Function)),
            "type_identifier" => self.pick((!is("name") || parent.kind() == "type_alias_declaration").then_some(Kind::Function), Some(Kind::Function)),
            "private_property_identifier" if parent.kind() == "field_definition" => self.pick(None, None),
            "property_identifier" if self.reading && node.prev_sibling().is_some_and(|sign| sign.kind() == "optional_chain") => self.pick(None, None),
            "property_identifier" if matches!(parent.kind(), "property_signature" | "enum_body") => self.pick((parent.kind() != "enum_body").then_some(Kind::Function), None),
            "property_identifier" | "private_property_identifier" => {
                let key = matches!(parent.kind(), "pair" | "pair_pattern") && !node.next_sibling().and_then(|_| parent.child_by_field_name("value")).is_some_and(is_function);
                self.pick(Some(Kind::Function), Some(if key { Kind::Property } else { Kind::Function }))
            }
            "identifier" | "shorthand_property_identifier_pattern" => {
                let holder = parent.kind();
                let class = matches!(holder, "class_heritage" | "extends_clause" | "new_expression" | "class_declaration" | "class")
                    || is("right") && parent.child_by_field_name("operator").is_some_and(|sign| sign.kind() == "instanceof");
                let function = matches!(holder, "function_declaration" | "function_expression" | "generator_function_declaration") && is("name");
                let parameter = parameter(node);
                let declared = parameter
                    || function
                    || matches!(holder, "import_specifier" | "import_clause" | "namespace_import" | "rest_pattern" | "array_pattern" | "pair_pattern")
                    || holder == "for_in_statement" && is("left")
                    || matches!(holder, "class_declaration" | "enum_declaration" | "variable_declarator") && is("name")
                    || holder == "assignment_pattern" && is("left")
                    || kind != "identifier";
                let holds_function = holder == "variable_declarator" && is("name") && parent.child_by_field_name("value").is_some_and(is_function);
                let called = holder == "call_expression" && is("function");
                let known = matches!(self.text(node), "console" | "window" | "document" | "Math" | "JSON" | "Object" | "Array" | "Promise" | "String" | "Number" | "Date");
                let reading = match () {
                    _ if class || function || holds_function || called || known => Some(Kind::Function),
                    _ if !self.text(node).contains(|sign: char| !sign.is_uppercase() && sign != '_') => Some(Kind::Operator),
                    _ if parameter => Some(Kind::Property),
                    _ => None,
                };
                self.pick((!declared).then_some(Kind::Property), reading)
            }
            _ => None,
        }
    }

    fn rust(&self, node: Node, kind: &str) -> Option<Paint> {
        let parent = node.parent()?;
        let is = |name: &str| parent.child_by_field_name(name) == Some(node);
        let holder = parent.kind();
        let text = self.text(node);
        match kind {
            "attribute_item" | "inner_attribute_item" => self.pick(Some(Kind::Comment), Some(Kind::String)),
            "mutable_specifier" if matches!(holder, "reference_type" | "reference_expression") => self.pick(Some(Kind::Property), Some(Kind::Keyword)),
            "mutable_specifier" | "crate" | "super" | "self" => self.pick(Some(Kind::Keyword), Some(Kind::Keyword)),
            "primitive_type" => self.pick(None, Some(Kind::Keyword)),
            "string_literal" | "raw_string_literal" | "char_literal" => self.pick(Some(Kind::String), Some(Kind::String)),
            "integer_literal" | "float_literal" => self.pick(Some(Kind::Value), Some(Kind::Value)),
            "boolean_literal" => self.pick(Some(Kind::Function), Some(Kind::Value)),
            "lifetime" if self.reading => Some(Whole(Some(Kind::Operator))),
            "'" => self.pick(None, None),
            "&" if holder != "binary_expression" => self.pick(None, Some(Kind::Operator)),
            "?" => self.pick(None, Some(Kind::Operator)),
            "|" if holder == "closure_parameters" => self.pick(None, Some(MUTED)),
            "label" if self.reading => Some(Whole(Some(Kind::Operator))),
            "..=" if !self.reading => Some(Split(2, None, Some(Kind::Operator))),
            ".." => self.pick(None, Some(MUTED)),
            "->" | "..=" | "..." => self.pick(Some(Kind::Operator), Some(MUTED)),
            "::" => self.pick(None, Some(MUTED)),
            "!" if holder == "macro_invocation" => self.pick(Some(Kind::Property), Some(Kind::Property)),
            "_" => self.pick(Some(Kind::Property), None),
            "type_identifier" | "identifier" | "field_identifier" | "shorthand_field_identifier" => {
                if text == "Self" {
                    return self.pick(None, Some(Kind::Keyword));
                }
                if holder == "macro_invocation" && is("macro") {
                    return self.pick(Some(Kind::Property), Some(Kind::Property));
                }
                let tried = holder == "tuple_struct_pattern" && is("type") && parent.parent().is_some_and(|pattern| pattern.kind() == "let_condition");
                let live = match text {
                    _ if tried => None,
                    "Some" | "None" | "Ok" | "Err" => Some(Kind::Function),
                    "Option" if kind == "type_identifier" => None,
                    _ if holder.ends_with("_item") && is("name") && !matches!(holder, "const_item" | "static_item" | "trait_item") => None,
                    _ if holder == "let_declaration" && is("pattern") => None,
                    _ => Some(Kind::Property),
                };
                let whole = if matches!(holder, "field_expression" | "scoped_identifier" | "generic_function") { parent } else { node };
                let called = whole.parent().is_some_and(|call| call.kind() == "call_expression" && call.child_by_field_name("function") == Some(whole));
                let named = whole == node || is("name") || is("field") || is("function");
                let capital = text.starts_with(char::is_uppercase);
                let reading = match () {
                    _ if capital && text.len() > 1 && !text.contains(char::is_lowercase) => Some(Kind::Operator),
                    _ if capital || called && named || matches!(holder, "function_item" | "function_signature_item") && is("name") => Some(Kind::Function),
                    _ => None,
                };
                self.pick(live, reading)
            }
            _ => None,
        }
    }

    fn python(&self, node: Node, kind: &str) -> Option<Paint> {
        const BUILTINS: [&str; 34] = [
            "abs", "all", "any", "bool", "bytes", "callable", "chr", "dict", "dir", "enumerate", "filter", "float", "format", "getattr", "hash", "input",
            "int", "isinstance", "iter", "len", "list", "map", "max", "min", "open", "print", "range", "repr", "reversed", "set", "sorted", "str", "sum", "type",
        ];
        let parent = node.parent()?;
        let is = |name: &str| parent.child_by_field_name(name) == Some(node);
        match kind {
            "@" if parent.kind() == "decorator" => self.pick(Some(Kind::Comment), Some(MUTED)),
            "identifier" | "." if decorates(node) => {
                let first = node.prev_sibling().is_none() && parent.kind() != "decorator" || matches!(parent.kind(), "decorator" | "call");
                match self.reading || first {
                    true => self.pick(Some(Kind::Comment), Some(MUTED)),
                    false => self.pick((kind == "identifier").then_some(Kind::Function), None),
                }
            }
            "string_start" | "string_content" | "string_end" => self.pick(Some(Kind::String), Some(Kind::String)),
            "integer" | "float" => self.pick(Some(Kind::Value), Some(Kind::Value)),
            "true" | "false" | "none" => self.pick(Some(Kind::Keyword), Some(Kind::Value)),
            "print" => self.pick(Some(Kind::Function), Some(Kind::Keyword)),
            "identifier" => {
                let defined = matches!(parent.kind(), "function_definition" | "class_definition") && is("name");
                let text = self.text(node);
                let attribute = parent.kind() == "attribute" && is("attribute") || parent.kind() == "dotted_name" && node.prev_sibling().is_some();
                match () {
                    _ if defined => self.pick(None, Some(Kind::Function)),
                    _ if attribute => self.pick(Some(Kind::Function), None),
                    _ if text == "print" => self.pick(Some(Kind::Function), Some(Kind::Keyword)),
                    _ if BUILTINS.contains(&text) => self.pick(Some(Kind::Function), Some(Kind::Function)),
                    _ => self.pick(Some(Kind::Property), None),
                }
            }
            _ => None,
        }
    }

    fn json(&self, node: Node, kind: &str) -> Option<Paint> {
        let parent = node.parent()?;
        match kind {
            "number" if !self.reading && self.text(node).starts_with('-') => Some(Split(1, Some(Kind::Operator), Some(Kind::Value))),
            "string" if parent.child_by_field_name("key") == Some(node) => self.pick(Some(Kind::Function), Some(Kind::Property)),
            "string" => self.pick(Some(Kind::String), Some(Kind::String)),
            "number" => self.pick(Some(Kind::Value), Some(Kind::Value)),
            "true" | "false" => self.pick(None, Some(Kind::Value)),
            "null" => self.pick(None, Some(Kind::Keyword)),
            ":" => self.pick(None, Some(Kind::Operator)),
            _ => None,
        }
    }

    fn toml(&self, node: Node, kind: &str) -> Option<Paint> {
        let header = |node: Node| matches!(node.kind(), "table" | "table_array_element");
        let in_header = node.parent().is_some_and(|parent| header(parent) || parent.kind() == "dotted_key" && parent.parent().is_some_and(header));
        match kind {
            "bare_key" | "quoted_key" | "." if in_header => self.pick(None, Some(Kind::Function)),
            "dotted_key" if !in_header => self.pick(Some(Kind::Function), Some(Kind::Property)),
            "bare_key" if node.parent().and_then(|pair| pair.parent()).is_some_and(|table| table.kind() == "inline_table") => self.pick(None, Some(Kind::Property)),
            "quoted_key" => self.pick(Some(Kind::String), Some(Kind::Property)),
            "bare_key" => self.pick(Some(Kind::Function), Some(Kind::Property)),
            "local_date" | "local_time" | "local_date_time" | "offset_date_time" => self.pick(Some(Kind::Value), Some(Kind::Value)),
            "string" => self.pick(Some(Kind::String), Some(Kind::String)),
            "integer" | "float" => self.pick(Some(Kind::Value), Some(Kind::Value)),
            "boolean" => self.pick(None, Some(Kind::Value)),
            "=" => self.pick(None, Some(MUTED)),
            "[" | "]" | "[[" | "]]" => self.pick((!in_header).then_some(MUTED), Some(MUTED)),
            _ => None,
        }
    }

    fn css(&self, node: Node, kind: &str) -> Option<Paint> {
        const COLORS: [&str; 24] = [
            "aqua", "beige", "black", "blue", "brown", "cyan", "fuchsia", "gold", "gray", "green", "grey", "lime", "magenta", "maroon", "navy", "olive",
            "orange", "pink", "purple", "red", "silver", "teal", "white", "yellow",
        ];
        let parent = node.parent()?;
        match kind {
            "property_name" | "plain_value" if self.text(node).starts_with("--") => self.pick(Some(Kind::Property), Some(Kind::Property)),
            "property_name" | "feature_name" => self.pick(Some(Kind::Function), Some(Kind::Property)),
            "class_selector" | "id_selector" if node.named_child_count() > 1 => None,
            "class_selector" => self.pick(Some(Kind::String), Some(Kind::String)),
            "id_selector" => self.pick(Some(Kind::Function), Some(Kind::String)),
            "class_name" | "tag_name" if parent.kind().starts_with("pseudo_") && node.prev_sibling().is_some_and(|sign| sign.kind().starts_with(':')) => self.pick(Some(Kind::Property), Some(Kind::String)),
            "class_name" => self.pick(Some(Kind::String), Some(Kind::String)),
            "id_name" => self.pick(Some(Kind::Function), Some(Kind::String)),
            "." | "#" | ":" | "::" if parent.kind().ends_with("_selector") => {
                let live = match kind {
                    "." => Some(Kind::String),
                    "#" => Some(Kind::Function),
                    _ => None,
                };
                self.pick(live, Some(Kind::String))
            }
            ">" | "+" | "~" if parent.kind().ends_with("_selector") => self.pick(None, Some(Kind::String)),
            "universal_selector" => self.pick(None, Some(Kind::String)),
            "+" | "-" | "*" | "/" => self.pick(None, Some(Kind::Operator)),
            "keyframes_name" => self.pick(Some(Kind::Property), Some(Kind::Function)),
            "from" | "to" => self.pick(Some(Kind::Operator), Some(Kind::String)),
            "integer_value" | "float_value" if parent.kind() == "keyframe_block" => self.pick(Some(Kind::Value), Some(Kind::String)),
            "string_value" | "plain_value" if parent.kind() == "arguments" && parent.prev_sibling().is_some_and(|name| self.text(name) == "url") => {
                self.pick(Some(Kind::String), Some(Kind::Property))
            }
            "tag_name" => self.pick(Some(Kind::Operator), Some(Kind::String)),
            "attribute_name" => self.pick(Some(Kind::Operator), Some(Kind::String)),
            "=" => self.pick(None, Some(Kind::Operator)),
            "string_value" if parent.kind() == "attribute_selector" => self.pick(Some(Kind::String), Some(Kind::Function)),
            "string_value" => self.pick(Some(Kind::String), Some(Kind::Property)),
            "plain_value" if COLORS.contains(&self.text(node)) => self.pick(Some(Kind::Keyword), None),
            "integer_value" | "float_value" => {
                let unit = node.named_child(0).map_or(node.end_byte(), |unit| unit.start_byte());
                let unit_color = match parent.kind() {
                    _ if !self.reading => Some(Kind::Value),
                    "feature_query" => Some(Kind::Function),
                    _ => None,
                };
                Some(Split(unit - node.start_byte(), Some(Kind::Value), unit_color))
            }
            "important" => self.pick(Some(Kind::Keyword), Some(Kind::Important)),
            "function_name" => self.pick(Some(Kind::Property), Some(Kind::Function)),
            "color_value" | "plain_value" => self.pick(None, None),
            _ if self.text(node).starts_with('@') && node.child_count() == 0 => self.pick(None, Some(Kind::Function)),
            _ => None,
        }
    }

    fn html(&self, node: Node, kind: &str) -> Option<Paint> {
        match kind {
            "doctype" if node.child_count() > 0 && !self.reading => Some(Whole(Some(Kind::Comment))),
            "<!" => Some(Whole(Some(MUTED))),
            _ if node.parent().is_some_and(|parent| parent.kind() == "doctype") && kind != ">" => Some(Whole(Some(Kind::Comment))),
            "tag_name" => self.pick(Some(Kind::Operator), Some(Kind::Operator)),
            "attribute_name" => self.pick(Some(Kind::Function), Some(Kind::String)),
            "quoted_attribute_value" if !self.reading => Some(Whole(Some(Kind::String))),
            "attribute_value" => self.pick(Some(Kind::String), Some(Kind::Function)),
            "=" => self.pick(None, Some(MUTED)),
            "entity" => self.pick(None, Some(Kind::Property)),
            "<" | ">" | "/>" | "</" | "\"" | "'" => Some(Whole(Some(MUTED))),
            _ if node.child_count() == 0 => self.pick(None, None),
            _ => None,
        }
    }
}

/// Whether a name of Python is the decorator itself, not one of its arguments.
fn decorates(node: Node) -> bool {
    let (mut node, mut parent) = (node, node.parent());
    while let Some(holder) = parent {
        match holder.kind() {
            "decorator" => return true,
            "attribute" => {}
            "call" if holder.child_by_field_name("function") == Some(node) => {}
            _ => return false,
        }
        (node, parent) = (holder, holder.parent());
    }
    false
}

fn is_function(node: Node) -> bool {
    matches!(node.kind(), "arrow_function" | "function_expression" | "generator_function")
}

/// Whether a name of JavaScript is a parameter, maybe with a default value or taken apart.
fn parameter(node: Node) -> bool {
    let (mut node, mut parent) = (node, node.parent());
    while let Some(holder) = parent {
        match holder.kind() {
            "formal_parameters" | "required_parameter" | "optional_parameter" => return true,
            "arrow_function" => return holder.child_by_field_name("parameter") == Some(node),
            "assignment_pattern" if holder.child_by_field_name("left") != Some(node) => return false,
            "assignment_pattern" | "rest_pattern" | "object_pattern" | "array_pattern" | "object_assignment_pattern" => {}
            _ => return false,
        }
        (node, parent) = (holder, holder.parent());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` of each color in the order of the code.
    fn colors(lang: &str, code: &str, reading: bool) -> Vec<(String, Kind)> {
        highlight(lang, code, 0, reading).into_iter().map(|(range, kind)| (code[range].to_owned(), kind)).collect()
    }

    fn color(lang: &str, code: &str, word: &str) -> (Option<Kind>, Option<Kind>) {
        let find = |reading| colors(lang, code, reading).into_iter().find(|(text, _)| text == word).map(|(_, kind)| kind);
        (find(false), find(true))
    }

    #[test]
    fn code_has_the_colors_measured_in_the_original() {
        let js = "const f = async (x, y = 2) => { return x.foo(y) + `t ${x}`; }; let o = { k: 1 }; class A {} o; if (true) /r/";
        for (word, live, reading) in [
            ("const", Some(Kind::Keyword), Some(Kind::Keyword)),
            ("f", None, Some(Kind::Function)),
            ("=", Some(Kind::Operator), Some(Kind::Operator)),
            ("2", Some(Kind::Value), Some(Kind::Value)),
            ("foo", Some(Kind::Function), Some(Kind::Function)),
            ("k", Some(Kind::Function), Some(Kind::Property)),
            ("A", None, Some(Kind::Function)),
            ("o", Some(Kind::Property), None),
            ("(", None, Some(MUTED)),
            ("true", None, Some(Kind::Value)),
            ("/r/", Some(Kind::String), Some(Kind::Regex)),
        ] {
            assert_eq!(color("js", js, word), (live, reading), "{word}");
        }
        let rust = "pub fn new(x: i32) -> Self { let mut v = vec![1]; v.push(3); None } const MAX: usize = 1;";
        for (word, live, reading) in [
            ("mut", Some(Kind::Keyword), Some(Kind::Keyword)),
            ("new", None, Some(Kind::Function)),
            ("i32", None, Some(Kind::Keyword)),
            ("->", Some(Kind::Operator), Some(MUTED)),
            ("vec", Some(Kind::Property), Some(Kind::Property)),
            ("push", Some(Kind::Property), Some(Kind::Function)),
            ("None", Some(Kind::Function), Some(Kind::Function)),
            ("MAX", Some(Kind::Property), Some(Kind::Operator)),
        ] {
            assert_eq!(color("rust", rust, word), (live, reading), "{word}");
        }
        assert_eq!(color("py", "import os\nprint(len(a.b))", "print"), (Some(Kind::Function), Some(Kind::Keyword)));
        assert_eq!(color("json", "{\"a\": null}", "\"a\""), (Some(Kind::Function), Some(Kind::Property)));
        assert_eq!(color("toml", "[a]\nn = 1", "n"), (Some(Kind::Function), Some(Kind::Property)));
        assert_eq!(color("html", "<a b=c>", "b"), (Some(Kind::Function), Some(Kind::String)));
        assert_eq!(color("css", ".a { color: red }", "color"), (Some(Kind::Function), Some(Kind::Property)));
        assert!(colors("brainfuck", "+", true).is_empty());
    }
}
