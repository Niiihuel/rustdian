//! Changes to the file of a base, with the layout and the words of the original (Fase 2 spec, «Bases»).

use rustdian_core::knowledge::{PropertyMap, PropertyValue, format_yaml};

use super::formula::{Expr, parse};
use super::{Base, direction, pairs, texts};

/// Before these goes what the original does not know.
const ROOT: [&str; 7] = ["filters", "formulas", "summaries", "properties", "views", "newItemFolder", "newItemTemplate"];
/// After these, the options of each layout.
const VIEW: [&str; 10] = ["type", "name", "filters", "groupBy", "groupOrder", "order", "sort", "limit", "summaries", ""];

fn in_order(map: PropertyMap, order: &[&str], unknown: usize) -> PropertyMap {
    let mut entries: Vec<_> = map.into_iter().collect();
    entries.sort_by_key(|(key, _)| key.as_str().and_then(|key| order.iter().position(|known| *known == key)).map_or(unknown, |at| at + 1));
    entries.into_iter().collect()
}

/// Sets a key, or takes it away.
pub fn put(map: &mut PropertyMap, key: &str, value: Option<PropertyValue>) {
    match value {
        Some(value) => drop(map.insert(key.into(), value)),
        None => drop(map.shift_remove(key)),
    }
}

/// The map under a key, which is made when it is missing.
pub fn inside<'a>(map: &'a mut PropertyMap, key: &str) -> &'a mut PropertyMap {
    let value = map.entry(key.into()).or_insert(PropertyValue::Null);
    if !value.is_mapping() {
        *value = PropertyMap::new().into();
    }
    value.as_mapping_mut().expect("it was just made one")
}

pub fn views(root: &mut PropertyMap) -> &mut Vec<PropertyValue> {
    let value = root.entry("views".into()).or_insert(PropertyValue::Null);
    if value.as_sequence().is_none_or(Vec::is_empty) {
        *value = vec![new_view("table", "Tabla")].into();
    }
    value.as_sequence_mut().expect("it was just made one")
}

pub fn new_view(kind: &str, name: &str) -> PropertyValue {
    let entries = [("type", kind), ("name", name)];
    entries.into_iter().map(|(key, value)| (key.into(), value.into())).collect::<PropertyMap>().into()
}

pub fn view(root: &mut PropertyMap, at: usize) -> Option<&mut PropertyMap> {
    views(root).get_mut(at)?.as_mapping_mut()
}

/// A property and its way, as they are written.
pub fn way(property: &str, down: bool) -> PropertyValue {
    let entries = [("property", plain_id(property)), ("direction", if down { "DESC" } else { "ASC" })];
    entries.into_iter().map(|(key, value)| (key.into(), value.into())).collect::<PropertyMap>().into()
}

/// `note.` is only written when the name would be read as something else.
pub fn plain_id(id: &str) -> &str {
    match id.strip_prefix("note.") {
        Some(name) if !name.contains('.') => name,
        _ => id,
    }
}

pub fn same_property(one: &str, other: &str) -> bool {
    plain_id(one) == plain_id(other)
}

/// The order after a click on a head: from the first, from the last, none. The last one that was chosen rules.
pub fn turn_sort(sort: &mut Vec<(String, bool)>, property: &str) {
    let way = sort.iter().position(|(known, _)| same_property(known, property)).map(|at| sort.remove(at).1);
    if way != Some(true) {
        sort.insert(0, (property.to_owned(), way == Some(false)));
    }
}

pub fn set_sort(view: &mut PropertyMap, sort: &[(String, bool)]) {
    let ways: Vec<_> = sort.iter().map(|(property, down)| way(property, *down)).collect();
    put(view, "sort", (!ways.is_empty()).then(|| ways.into()));
}

pub fn set_order(view: &mut PropertyMap, order: &[String]) {
    put(view, "order", Some(order.iter().map(|id| PropertyValue::from(plain_id(id))).collect::<Vec<_>>().into()));
}

/// Forgets a formula wherever it was used.
pub fn remove_formula(root: &mut PropertyMap, name: &str) {
    let id = format!("formula.{name}");
    for key in ["formulas", "properties"] {
        let map = inside(root, key);
        map.shift_remove(if key == "formulas" { name } else { &id });
        if map.is_empty() {
            root.shift_remove(key);
        }
    }
    for view in views(root).iter_mut().filter_map(PropertyValue::as_mapping_mut) {
        if view.contains_key("order") {
            let order: Vec<_> = texts(view.get("order")).into_iter().filter(|known| *known != id).collect();
            set_order(view, &order);
        }
        let sort: Vec<_> = view.get("sort").and_then(PropertyValue::as_sequence).into_iter().flatten().filter_map(direction).filter(|(known, _)| *known != id).collect();
        set_sort(view, &sort);
        if view.get("groupBy").and_then(direction).is_some_and(|(known, _)| known == id) {
            view.shift_remove("groupBy");
            view.shift_remove("groupOrder");
        }
        if let Some(summaries) = view.get_mut("summaries").and_then(PropertyValue::as_mapping_mut) {
            summaries.shift_remove(&id);
        }
    }
}

pub fn set_summary(view: &mut PropertyMap, column: &str, name: Option<&str>) {
    let summaries = inside(view, "summaries");
    let known = pairs(Some(&(&*summaries).clone().into())).map(|(key, _)| key).find(|key| same_property(key, column));
    put(summaries, &known.unwrap_or_else(|| plain_id(column).to_owned()), name.map(Into::into));
    if summaries.is_empty() {
        view.shift_remove("summaries");
    }
}

/// The name that the notes and the formulas are shown with.
pub fn set_shown_name(root: &mut PropertyMap, id: &str, name: Option<&str>) {
    let known = pairs(root.get("properties")).map(|(key, _)| key).find(|key| same_property(key, id));
    let key = known.unwrap_or_else(|| if id.contains('.') { id.to_owned() } else { format!("note.{id}") });
    let all = inside(root, "properties");
    put(inside(all, &key), "displayName", name.map(Into::into));
    if all.get(&key).and_then(PropertyValue::as_mapping).is_some_and(PropertyMap::is_empty) {
        all.shift_remove(&key);
    }
    if all.is_empty() {
        root.shift_remove("properties");
    }
}

impl Base {
    /// The text of the file after a change.
    pub fn changed(&self, change: impl FnOnce(&mut PropertyMap)) -> Result<String, String> {
        let mut root = self.raw.clone();
        views(&mut root);
        change(&mut root);
        for view in views(&mut root).iter_mut().filter_map(PropertyValue::as_mapping_mut) {
            *view = in_order(std::mem::take(view), &VIEW, VIEW.len());
        }
        format_yaml(&in_order(root, &ROOT, 0)).map_err(|error| error.to_string())
    }
}

// --- Filters

/// What the filter editor changes.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Rule(String),
    /// A rule being chosen, which may not be finished.
    Draft(Rule),
    /// `and`, `or` or `not`.
    Group(String, Vec<Node>),
}

pub const JOINTS: [(&str, &str); 3] = [
    ("and", "Todos los siguientes son verdaderos"),
    ("or", "Cualquiera de los siguientes son verdaderos"),
    ("not", "Ninguno de los siguientes son verdaderos"),
];

impl Node {
    fn read(value: &PropertyValue) -> Option<Self> {
        if let Some(rule) = value.as_str() {
            return Some(Self::Rule(rule.to_owned()));
        }
        let (kind, rules) = pairs(Some(value)).next()?;
        Some(Self::Group(kind, rules.as_sequence().into_iter().flatten().filter_map(Self::read).collect()))
    }

    /// The filters of the base or of a view, always as a group.
    pub fn root(value: Option<&PropertyValue>) -> Self {
        match value.and_then(Self::read) {
            Some(group @ Self::Group(..)) => group,
            rule => Self::Group("and".into(), rule.into_iter().collect()),
        }
    }

    /// Without what is not finished.
    pub fn write(&self) -> Option<PropertyValue> {
        match self {
            Self::Rule(_) | Self::Draft(_) => Some(self.text()).filter(|rule| !rule.trim().is_empty()).map(Into::into),
            Self::Group(kind, rules) => {
                let rules: Vec<_> = rules.iter().filter_map(Self::write).collect();
                (!rules.is_empty()).then(|| [(kind.as_str().into(), rules.into())].into_iter().collect::<PropertyMap>().into())
            }
        }
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Rule(_) | Self::Draft(_) => usize::from(!self.text().trim().is_empty()),
            Self::Group(_, rules) => rules.iter().map(Self::count).sum(),
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Rule(rule) => rule.clone(),
            Self::Draft(rule) => rule.write(),
            Self::Group(..) => String::new(),
        }
    }

    /// Its three parts, when it has them.
    pub fn rule(&self) -> Option<Rule> {
        match self {
            Self::Rule(rule) => Rule::read(rule),
            Self::Draft(rule) => Some(rule.clone()),
            Self::Group(..) => None,
        }
    }

    pub fn at(&mut self, path: &[usize]) -> Option<&mut Self> {
        let Some((first, rest)) = path.split_first() else { return Some(self) };
        match self {
            Self::Group(_, rules) => rules.get_mut(*first)?.at(rest),
            _ => None,
        }
    }

    pub fn remove(&mut self, path: &[usize]) {
        if let Some((last, above)) = path.split_last()
            && let Some(Self::Group(_, rules)) = self.at(above)
            && *last < rules.len()
        {
            rules.remove(*last);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Text(String),
    Number(f64),
    Bool(bool),
    Link(String, Option<String>),
}

impl Literal {
    fn read(expr: &Expr) -> Option<Self> {
        let text = |expr: &Expr| if let Expr::Text(text) = expr { Some(text.clone()) } else { None };
        match expr {
            Expr::Text(text) => Some(Self::Text(text.clone())),
            Expr::Number(number) => Some(Self::Number(*number)),
            Expr::Negative(number) => if let Expr::Number(number) = **number { Some(Self::Number(-number)) } else { None },
            Expr::Bool(on) => Some(Self::Bool(*on)),
            Expr::Call(name, args) if name == "link" && matches!(args.len(), 1 | 2) => {
                Some(Self::Link(text(&args[0])?, match args.get(1) { Some(alias) => Some(text(alias)?), None => None }))
            }
            _ => None,
        }
    }

    fn write(&self) -> String {
        let quoted = |text: &str| serde_json::Value::from(text).to_string();
        match self {
            Self::Text(text) => quoted(text),
            Self::Number(number) => number.to_string(),
            Self::Bool(on) => on.to_string(),
            Self::Link(target, None) => format!("link({})", quoted(target)),
            Self::Link(target, Some(alias)) => format!("link({}, {})", quoted(target), quoted(alias)),
        }
    }

    /// What its field has.
    pub fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Number(number) => number.to_string(),
            Self::Bool(on) => on.to_string(),
            Self::Link(target, None) => format!("[[{target}]]"),
            Self::Link(target, Some(alias)) => format!("[[{target}|{alias}]]"),
        }
    }

    pub fn typed(text: &str, number: bool) -> Option<Self> {
        if number {
            return text.trim().replace(',', ".").parse().ok().filter(|number: &f64| number.is_finite()).map(Self::Number);
        }
        let link = text.strip_prefix("[[").and_then(|text| text.strip_suffix("]]")).filter(|link| !link.contains("[["));
        Some(match link {
            Some(link) => match link.split_once('|') {
                Some((target, alias)) => Self::Link(target.to_owned(), Some(alias.to_owned())),
                None => Self::Link(link.to_owned(), None),
            },
            None => Self::Text(text.to_owned()),
        })
    }
}

/// What a property is for the filters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Number,
    Text,
    List,
    Date,
    Check,
    File,
    Other,
}

const NUMBER_TESTS: &[(&str, &str)] = &[("==", "="), ("!=", "≠"), ("<", "<"), ("<=", "≤"), (">", ">"), (">=", "≥"), ("isEmpty", "is empty"), ("!isEmpty", "is not empty")];
const DATE_TESTS: &[(&str, &str)] = &[("==", "on"), ("!=", "not on"), ("<", "before"), ("<=", "on or before"), (">", "after"), (">=", "on or after"), ("isEmpty", "is empty"), ("!isEmpty", "is not empty")];
const TEXT_TESTS: &[(&str, &str)] = &[
    ("==", "is"), ("!=", "is not"), ("startsWith", "starts with"), ("endsWith", "ends with"), ("isEmpty", "is empty"), ("contains", "contains"),
    ("containsAny", "contains any of"), ("containsAll", "contains all of"), ("!startsWith", "does not start with"), ("!endsWith", "does not end with"),
    ("!isEmpty", "is not empty"), ("!contains", "does not contain"), ("!containsAny", "does not contain any of"), ("!containsAll", "does not contain all of"),
];
const LIST_TESTS: &[(&str, &str)] = &[
    ("==", "is exactly"), ("!=", "is not exactly"), ("isEmpty", "is empty"), ("contains", "contains"), ("containsAny", "contains any of"), ("containsAll", "contains all of"),
    ("!isEmpty", "is not empty"), ("!contains", "does not contain"), ("!containsAny", "does not contain any of"), ("!containsAll", "does not contain all of"),
];
const FILE_TESTS: &[(&str, &str)] = &[
    ("hasLink", "links to"), ("inFolder", "in folder"), ("hasTag", "has tag"), ("hasProperty", "has property"),
    ("!hasLink", "does not link to"), ("!inFolder", "is not in folder"), ("!hasTag", "does not have tag"), ("!hasProperty", "does not have property"),
];

impl Kind {
    /// How a test is written and how it is shown.
    pub fn tests(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Number => NUMBER_TESTS,
            Self::Date => DATE_TESTS,
            Self::Text => TEXT_TESTS,
            Self::List => LIST_TESTS,
            Self::File => FILE_TESTS,
            Self::Check => &TEXT_TESTS.split_at(2).0,
            Self::Other => &[("==", "is"), ("!=", "is not"), ("isEmpty", "is empty"), ("!isEmpty", "is not empty")],
        }
    }
}

/// A filter that the editor can show with its three parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub property: String,
    pub test: String,
    pub values: Vec<Literal>,
}

fn property_of(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.clone()),
        Expr::Field(base, name) => match &**base {
            Expr::Name(kind) if ["file", "formula", "note"].contains(&kind.as_str()) => Some(format!("{kind}.{name}")),
            _ => None,
        },
        Expr::At(base, name) => match (&**base, &**name) {
            (Expr::Name(kind), Expr::Text(name)) if ["formula", "note"].contains(&kind.as_str()) => Some(format!("{kind}.{name}")),
            _ => None,
        },
        _ => None,
    }
}

/// How a property is called in a formula.
pub fn property_text(id: &str) -> String {
    let (kind, name) = id.split_once('.').filter(|(kind, _)| ["file", "formula", "note"].contains(kind)).unwrap_or(("", id));
    let simple = !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    match (kind, simple) {
        ("", true) => name.to_owned(),
        (kind, true) => format!("{kind}.{name}"),
        (kind, false) => format!("{}[{}]", if kind.is_empty() { "note" } else { kind }, serde_json::Value::from(name)),
    }
}

impl Rule {
    pub fn read(text: &str) -> Option<Self> {
        fn method(expr: &Expr, no: &str) -> Option<Rule> {
            let Expr::Method(base, name, args) = expr else { return None };
            let known = [TEXT_TESTS, FILE_TESTS].concat().iter().any(|(test, _)| test == name);
            let values = args.iter().map(Literal::read).collect::<Option<Vec<_>>>()?;
            known.then_some(Rule { property: property_of(base)?, test: format!("{no}{name}"), values })
        }
        let expr = parse(text)?;
        match &expr {
            Expr::Binary(sign, left, right) if DATE_TESTS.iter().any(|(test, _)| test == sign) => {
                Some(Self { property: property_of(left)?, test: (*sign).to_owned(), values: vec![Literal::read(right)?] })
            }
            Expr::Not(inner) => method(inner, "!"),
            expr => method(expr, ""),
        }
    }

    pub fn takes_values(&self) -> bool {
        !self.test.ends_with("isEmpty")
    }

    /// Whether it takes several values, each one as a pill.
    pub fn takes_many(&self) -> bool {
        ["containsAny", "containsAll", "hasTag"].contains(&self.test.trim_start_matches('!'))
    }

    /// Empty while it says nothing yet.
    pub fn write(&self) -> String {
        let property = property_text(&self.property);
        let values: Vec<_> = self.values.iter().map(Literal::write).collect();
        match (self.test.strip_prefix('!').filter(|_| self.test != "!="), values.first()) {
            _ if !self.takes_values() => format!("{}{property}.isEmpty()", if self.test.starts_with('!') { "!" } else { "" }),
            (_, None) => String::new(),
            (Some(test), _) => format!("!{property}.{test}({})", values.join(", ")),
            (None, Some(value)) if self.test.starts_with(['=', '!', '<', '>']) => format!("{property} {} {value}", self.test),
            _ => format!("{property}.{}({})", self.test, values.join(", ")),
        }
    }
}

/// What a new note needs to be in a view: its folder and its properties.
pub fn note_for(filters: [&Node; 2]) -> (Option<String>, Vec<(String, PropertyValue)>) {
    fn read(node: &Node, folder: &mut Option<String>, properties: &mut Vec<(String, PropertyValue)>) {
        let rule = match node {
            Node::Group(kind, rules) if kind == "and" => return rules.iter().for_each(|rule| read(rule, folder, properties)),
            Node::Group(..) => return,
            node => node.rule(),
        };
        let Some(rule) = rule else { return };
        let value = match rule.values.first() {
            Some(Literal::Text(text)) => PropertyValue::from(text.as_str()),
            Some(Literal::Number(number)) if number.fract() == 0. => (*number as i64).into(),
            Some(Literal::Number(number)) => (*number).into(),
            Some(Literal::Bool(on)) => (*on).into(),
            Some(link) => link.text().into(),
            None => return,
        };
        let property = plain_id(&rule.property);
        match (property, rule.test.as_str()) {
            ("file", "inFolder") => *folder = value.as_str().map(|path| path.trim_matches('/').to_owned()),
            ("file", "hasTag") => properties.push(("tags".into(), rule.values.iter().map(|tag| PropertyValue::from(tag.text())).collect::<Vec<_>>().into())),
            (property, "==") if !property.starts_with("file.") && !property.starts_with("formula.") => {
                properties.push((property.trim_start_matches("note.").to_owned(), value));
            }
            (property, "contains") if !property.contains('.') => properties.push((property.to_owned(), vec![value].into())),
            _ => {}
        }
    }
    let (mut folder, mut properties) = (None, Vec::new());
    filters.into_iter().for_each(|node| read(node, &mut folder, &mut properties));
    (folder, properties)
}
