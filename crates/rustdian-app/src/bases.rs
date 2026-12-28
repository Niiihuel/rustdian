//! Bases: the files that ask for notes and show them in a table (Fase 2 spec, «Bases»).

#[path = "bases/cards.rs"]
mod cards;
#[path = "bases/cells.rs"]
mod cells;
#[path = "bases/edit.rs"]
mod edit;
#[path = "bases/formula.rs"]
mod formula;
#[path = "bases/inside.rs"]
pub mod inside;
#[path = "bases/panel.rs"]
pub mod panel;
#[path = "bases/summary.rs"]
mod summary;
#[path = "bases/value.rs"]
mod value;
#[path = "bases/table.rs"]
pub mod table;

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use rustdian_core::compare_names;
use rustdian_core::knowledge::{KnowledgeIndex, PropertyMap, PropertyValue, parse_property_value};

use formula::{Expr, parse};
pub use value::{Answer, Scope, Value};

#[derive(Debug)]
enum Filter {
    /// With its text, for its error.
    Rule(String, Option<Expr>),
    All(Vec<Filter>),
    Any(Vec<Filter>),
    None(Vec<Filter>),
}

#[derive(Debug, Default)]
pub struct View {
    pub kind: String,
    pub name: String,
    filters: Option<Filter>,
    pub order: Vec<String>,
    /// With whether it goes from the last to the first.
    pub sort: Vec<(String, bool)>,
    pub group: Option<(String, bool)>,
    pub limit: Option<usize>,
    pub widths: Vec<(String, f32)>,
}

#[derive(Debug, Default)]
pub struct Base {
    /// The whole file, for its changes.
    raw: PropertyMap,
    filters: Option<Filter>,
    pub formulas: Vec<(String, Option<Expr>)>,
    /// The names that some properties are shown with.
    pub names: Vec<(String, String)>,
    pub views: Vec<View>,
}

/// Notes that share a value of the property that groups them.
#[derive(Debug)]
pub struct Group {
    pub key: Option<Value>,
    pub files: Vec<PathBuf>,
}

fn texts(value: Option<&PropertyValue>) -> Vec<String> {
    let values = value.and_then(PropertyValue::as_sequence).into_iter().flatten();
    values.filter_map(PropertyValue::as_str).map(str::to_owned).collect()
}

fn pairs(value: Option<&PropertyValue>) -> impl Iterator<Item = (String, &PropertyValue)> {
    let values = value.and_then(PropertyValue::as_mapping).into_iter().flatten();
    values.filter_map(|(key, value)| Some((key.as_str()?.to_owned(), value)))
}

/// A property and whether it goes backwards.
fn direction(value: &PropertyValue) -> Option<(String, bool)> {
    let down = value.get("direction").and_then(PropertyValue::as_str).is_some_and(|way| way.eq_ignore_ascii_case("desc"));
    Some((value.get("property")?.as_str()?.to_owned(), down))
}

impl Filter {
    fn read(value: &PropertyValue) -> Option<Self> {
        if let Some(rule) = value.as_str() {
            return (!rule.trim().is_empty()).then(|| Self::Rule(rule.to_owned(), parse(rule)));
        }
        let (kind, rules) = pairs(Some(value)).next()?;
        let rules = rules.as_sequence().into_iter().flatten().filter_map(Self::read).collect();
        match kind.as_str() {
            "and" => Some(Self::All(rules)),
            "or" => Some(Self::Any(rules)),
            "not" => Some(Self::None(rules)),
            _ => None,
        }
    }

    fn keeps(&self, scope: &Scope) -> Result<bool, String> {
        match self {
            Self::Rule(_, Some(rule)) => scope.eval(rule).map(|value| value.is_true()),
            Self::Rule(text, None) => Err(format!("No se puede leer el filtro: {text}")),
            Self::All(rules) => rules.iter().try_fold(true, |all, rule| Ok(all && rule.keeps(scope)?)),
            Self::Any(rules) => rules.iter().try_fold(rules.is_empty(), |any, rule| Ok(any || rule.keeps(scope)?)),
            Self::None(rules) => rules.iter().try_fold(true, |none, rule| Ok(none && !rule.keeps(scope)?)),
        }
    }
}

impl View {
    pub fn is_filtered(&self) -> bool {
        self.filters.is_some()
    }

    fn read(value: &PropertyValue) -> Self {
        let text = |key: &str| value.get(key).and_then(PropertyValue::as_str).unwrap_or_default().to_owned();
        Self {
            kind: text("type"),
            name: text("name"),
            filters: value.get("filters").and_then(Filter::read),
            order: texts(value.get("order")),
            sort: value.get("sort").and_then(PropertyValue::as_sequence).into_iter().flatten().filter_map(direction).collect(),
            group: value.get("groupBy").and_then(direction),
            limit: value.get("limit").and_then(PropertyValue::as_u64).map(|limit| limit as usize),
            widths: pairs(value.get("columnSize")).filter_map(|(name, width)| Some((name, width.as_f64()? as f32))).collect(),
        }
    }
}

/// What is empty goes last whichever the way.
fn ordered(a: &Value, b: &Value, down: bool) -> Ordering {
    match (matches!(a, Value::Null), matches!(b, Value::Null)) {
        (false, false) if down => b.order(a),
        (false, false) => a.order(b),
        (a, b) => a.cmp(&b),
    }
}

impl Base {
    pub fn read(text: &str) -> Result<Self, String> {
        let value = if text.trim().is_empty() { PropertyValue::Null } else { parse_property_value(text).map_err(|error| error.to_string())? };
        if !matches!(value, PropertyValue::Null | PropertyValue::Mapping(_)) {
            return Err("El archivo no es una base".into());
        }
        let mut views: Vec<View> = value.get("views").and_then(PropertyValue::as_sequence).into_iter().flatten().map(View::read).collect();
        if views.is_empty() {
            views.push(View { kind: "table".into(), name: "Tabla".into(), ..View::default() });
        }
        Ok(Self {
            raw: value.as_mapping().cloned().unwrap_or_default(),
            filters: value.get("filters").and_then(Filter::read),
            formulas: pairs(value.get("formulas")).map(|(name, text)| (name, text.as_str().and_then(parse))).collect(),
            names: pairs(value.get("properties")).filter_map(|(key, value)| Some((key, value.get("displayName")?.as_str()?.to_owned()))).collect(),
            views,
        })
    }

    pub fn scope<'a>(&'a self, index: &'a KnowledgeIndex, this: &'a Path, file: &'a Path, now: NaiveDateTime) -> Scope<'a> {
        Scope { index, file, this, formulas: &self.formulas, now, inner: &[], depth: 0 }
    }

    /// A column of a file: `file.name`, `formula.price`, `note.author` or `author`.
    pub fn cell(&self, scope: &Scope, column: &str) -> Answer {
        match column.split_once('.') {
            Some(("file", field)) => scope.field(scope.file_value(scope.file), field),
            Some(("formula", name)) => scope.formula(name),
            Some(("note", name)) => Ok(scope.property(scope.file, name)),
            _ => Ok(scope.property(scope.file, column)),
        }
    }

    /// The files that a view shows, in their order.
    pub fn run(&self, view: &View, index: &KnowledgeIndex, this: &Path, now: NaiveDateTime) -> Result<Vec<Group>, String> {
        let files = index.notes().chain(index.attachments());
        let mut rows = Vec::new();
        for file in files.filter(|file| !index.hides(file)) {
            let scope = self.scope(index, this, &file.path, now);
            let keeps = |filter: &Option<Filter>| filter.as_ref().map_or(Ok(true), |filter| filter.keeps(&scope));
            if keeps(&self.filters)? && keeps(&view.filters)? {
                let cell = |column: &str| self.cell(&scope, column).unwrap_or_default();
                let sort: Vec<Value> = view.sort.iter().map(|(column, _)| cell(column)).collect();
                rows.push((view.group.as_ref().map(|(column, _)| cell(column)), sort, file));
            }
        }
        let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        rows.sort_by(|(group_a, a, file_a), (group_b, b, file_b)| {
            let group = group_a.as_ref().zip(group_b.as_ref()).zip(view.group.as_ref());
            let group = group.map_or(Ordering::Equal, |((a, b), (_, down))| ordered(a, b, *down));
            let sort = a.iter().zip(b).zip(&view.sort).map(|((a, b), (_, down))| ordered(a, b, *down));
            let sort = sort.fold(Ordering::Equal, Ordering::then);
            group.then(sort).then_with(|| compare_names(&name(&file_a.path), &name(&file_b.path))).then_with(|| file_a.path.cmp(&file_b.path))
        });
        let mut groups: Vec<Group> = Vec::new();
        for (key, _, file) in rows.into_iter().take(view.limit.unwrap_or(usize::MAX)) {
            match groups.last_mut().filter(|group| match (&group.key, &key) {
                (Some(a), Some(b)) => ordered(a, b, false).is_eq(),
                _ => true,
            }) {
                Some(group) => group.files.push(file.path.clone()),
                None => groups.push(Group { key, files: vec![file.path.clone()] }),
            }
        }
        Ok(groups)
    }
}

#[cfg(test)]
#[path = "bases/tests.rs"]
mod tests;
