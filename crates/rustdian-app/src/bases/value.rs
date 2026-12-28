//! What the formulas of a base work with, checked answer by answer against the original.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Timelike};
use rustdian_core::knowledge::{KnowledgeIndex, PropertyValue, Wikilink, value_link};
use rustdian_core::{Regex, compare_names};

use super::formula::Expr;
use super::super::daily::format_date;
use super::super::recovery::{how_long, time_ago};

const DAY: i64 = 86_400_000;

#[derive(Debug, Clone, Default)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    /// Without its `#`.
    Tag(String),
    /// With whether it has a time.
    Date(NaiveDateTime, bool),
    /// A date that is shown as the time from now.
    Relative(NaiveDateTime),
    /// Months, which have no fixed length, and milliseconds.
    Duration(i32, i64),
    List(Vec<Value>),
    Object(Vec<(String, Value)>),
    Link(String, Option<String>),
    Url(String, Option<String>),
    /// With its path in the vault.
    File(PathBuf, String),
    Image(String),
    Icon(String),
    Html(String),
    Regex(Regex, bool),
}

/// What went wrong, as the original says it.
pub type Answer = Result<Value, String>;

/// Where a formula is read: a file of the vault, and the base it is for.
#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub index: &'a KnowledgeIndex,
    pub file: &'a Path,
    pub this: &'a Path,
    /// `None` when it is badly written.
    pub formulas: &'a [(String, Option<Expr>)],
    pub now: NaiveDateTime,
    /// `value`, `index` and `acc` inside `map`, `filter` and `reduce`.
    pub inner: &'a [(&'static str, Value)],
    pub depth: usize,
}

fn read_date(text: &str) -> Option<Value> {
    if text.len() == 10 {
        return NaiveDate::parse_from_str(text, DAY_FORMAT).ok().map(|day| Value::Date(day.into(), false));
    }
    if text.len() < 16 || !text.is_char_boundary(10) || !text[..10].bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    let text = text.replacen(' ', "T", 1);
    if let Ok(moment) = DateTime::parse_from_rfc3339(&text) {
        return Some(Value::Date(moment.with_timezone(&Local).naive_local(), true));
    }
    let read = |format| NaiveDateTime::parse_from_str(&text, format).ok();
    read("%Y-%m-%dT%H:%M:%S%.f").or_else(|| read("%Y-%m-%dT%H:%M")).map(|moment| Value::Date(moment, true))
}

const DAY_FORMAT: &str = "%Y-%m-%d";

fn read_duration(text: &str) -> Option<(i32, i64)> {
    let text = text.trim();
    if let Some(iso) = text.strip_prefix('P') {
        let (mut months, mut ms, mut time, mut digits) = (0, 0, false, String::new());
        for ch in iso.chars() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                continue;
            }
            if ch == 'T' && digits.is_empty() {
                time = true;
                continue;
            }
            let unit = match (ch, time) {
                ('Y', false) => "y",
                ('M', false) => "M",
                ('W', false) => "w",
                ('D', false) => "d",
                ('H', true) => "h",
                ('M', true) => "m",
                ('S', true) => "s",
                _ => return None,
            };
            let (more_months, more_ms) = read_duration(&format!("{}{unit}", std::mem::take(&mut digits)))?;
            (months, ms) = (months + more_months, ms + more_ms);
        }
        return digits.is_empty().then_some((months, ms));
    }
    let (sign, rest) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    let count = sign * rest[..end].parse::<i64>().ok().filter(|count| *count < 1_000_000)?;
    let ms = |unit: i64| Some((0, count * unit));
    match rest[end..].trim_start() {
        "y" | "year" | "years" => Some((count as i32 * 12, 0)),
        "M" | "month" | "months" => Some((count as i32, 0)),
        "w" | "week" | "weeks" => ms(7 * DAY),
        "d" | "day" | "days" => ms(DAY),
        "h" | "hour" | "hours" => ms(DAY / 24),
        "m" | "minute" | "minutes" => ms(60_000),
        "s" | "second" | "seconds" => ms(1000),
        _ => None,
    }
}

/// The day that does not exist in the new month goes on into the next one.
fn later(date: NaiveDateTime, (months, ms): (i32, i64)) -> Option<NaiveDateTime> {
    let month = date.year() * 12 + date.month0() as i32 + months;
    let first = NaiveDate::from_ymd_opt(month.div_euclid(12), month.rem_euclid(12) as u32 + 1, 1)?;
    first.checked_add_days(Days::new(date.day0().into()))?.and_time(date.time()).checked_add_signed(TimeDelta::milliseconds(ms))
}

/// The number that is closest with those decimals; one in the middle goes away from zero.
fn fixed(number: f64, decimals: usize) -> String {
    let decimals = decimals.min(100);
    let exact = format!("{:.*}", decimals + 40, number.abs());
    let rest = &exact[exact.len() - 40..];
    if rest.starts_with('5') && rest[1..].bytes().all(|digit| digit == b'0') {
        let up = number.abs() + 0.5 * 0.1f64.powi(decimals as i32);
        return format!("{}{up:.decimals$}", if number < 0. { "-" } else { "" });
    }
    format!("{number:.decimals$}")
}

fn number_text(number: f64) -> String {
    match number {
        _ if number.is_nan() => "NaN".into(),
        _ if number.is_infinite() => if number > 0. { "Infinity" } else { "-Infinity" }.into(),
        0. => "0".into(),
        _ => number.to_string(),
    }
}

/// A part of a text or of a list; negative places count from the end.
fn part(len: usize, start: f64, end: Option<f64>) -> std::ops::Range<usize> {
    let place = |at: f64| if at < 0. { (len as f64 + at.trunc()).max(0.) as usize } else { (at as usize).min(len) };
    let start = place(start);
    start..place(end.unwrap_or(len as f64)).max(start)
}

fn title(text: &str) -> String {
    let mut starts = true;
    let letter = |ch: char| {
        let first = std::mem::replace(&mut starts, ch.is_whitespace());
        if first { ch.to_uppercase().collect::<String>() } else { ch.to_lowercase().collect() }
    };
    text.chars().map(letter).collect()
}

impl Value {
    /// How a property of a note is read.
    pub fn of_property(key: &str, value: &PropertyValue) -> Self {
        let tag = |text: &str| Self::Tag(text.trim_start_matches('#').to_owned());
        if key.eq_ignore_ascii_case("tags") {
            match value {
                PropertyValue::String(text) => return Self::List(text.split([',', ' ']).filter(|tag| !tag.is_empty()).map(tag).collect()),
                PropertyValue::Sequence(values) => return Self::List(values.iter().filter_map(PropertyValue::as_str).map(tag).collect()),
                _ => {}
            }
        }
        match value {
            PropertyValue::Null => Self::Null,
            PropertyValue::Bool(on) => Self::Bool(*on),
            PropertyValue::Number(number) => Self::Number(number.as_f64().unwrap_or(f64::NAN)),
            PropertyValue::String(text) => {
                if let Some(link) = value_link(text).filter(|_| text.starts_with("[[")) {
                    return Self::Link(link.target, link.alias);
                }
                if (text.starts_with("http://") || text.starts_with("https://")) && !text.contains(char::is_whitespace) {
                    return Self::Url(text.clone(), None);
                }
                read_date(text).unwrap_or_else(|| Self::Text(text.clone()))
            }
            PropertyValue::Sequence(values) => Self::List(values.iter().map(|value| Self::of_property("", value)).collect()),
            PropertyValue::Mapping(values) => {
                let key = |key: &PropertyValue| key.as_str().map(str::to_owned).unwrap_or_else(|| Self::of_property("", key).text());
                Self::Object(values.iter().map(|(name, value)| (key(name), Self::of_property("", value))).collect())
            }
            PropertyValue::Tagged(tagged) => Self::of_property(key, &tagged.value),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Null => "Null",
            Self::Bool(_) => "Boolean",
            Self::Number(_) => "Number",
            Self::Text(_) | Self::Icon(_) => "String",
            Self::Tag(_) => "Tag",
            Self::Date(..) | Self::Relative(_) => "Date",
            Self::Duration(..) => "Duration",
            Self::List(_) => "List",
            Self::Object(_) => "Object",
            Self::Link(..) => "Link",
            Self::Url(..) => "URL",
            Self::File(..) => "File",
            Self::Image(_) => "Image",
            Self::Html(_) => "HTML",
            Self::Regex(..) => "RegExp",
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(on) => on.to_string(),
            Self::Number(number) => number_text(*number),
            Self::Text(text) | Self::Icon(text) | Self::Html(text) | Self::Url(text, _) => text.clone(),
            Self::Tag(tag) => format!("#{tag}"),
            Self::Date(date, false) => date.format(DAY_FORMAT).to_string(),
            Self::Date(date, true) => date.format("%Y-%m-%dT%H:%M:%S").to_string(),
            Self::Relative(date) => {
                let ms = (Local::now().naive_local() - *date).num_milliseconds();
                if ms < 0 { format!("en {}", how_long(ms)) } else { time_ago(ms) }
            }
            Self::Duration(..) => how_long(self.milliseconds().unwrap_or(0.) as i64),
            Self::List(values) => values.iter().map(Self::text).collect::<Vec<_>>().join(", "),
            Self::Object(values) => {
                serde_json::Value::Object(values.iter().map(|(name, value)| (name.clone(), value.text().into())).collect()).to_string()
            }
            Self::Link(target, Some(alias)) => format!("[[{target}|{alias}]]"),
            Self::Link(target, None) => format!("[[{target}]]"),
            Self::File(_, place) => place.clone(),
            Self::Image(source) => format!("![[{source}]]"),
            Self::Regex(regex, _) => format!("/{regex}/"),
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Null => true,
            Self::Text(text) => text.is_empty(),
            Self::List(values) => values.is_empty(),
            Self::Object(values) => values.is_empty(),
            _ => false,
        }
    }

    pub fn is_true(&self) -> bool {
        match self {
            Self::Bool(on) => *on,
            Self::Number(number) => *number != 0. && !number.is_nan(),
            _ => !self.is_empty(),
        }
    }

    /// Of a duration; months are those that start today.
    fn milliseconds(&self) -> Option<f64> {
        let Self::Duration(months, ms) = self else { return None };
        let now = Local::now().naive_local();
        let of_months = if *months == 0 { 0 } else { (later(now, (*months, 0))? - now).num_milliseconds() };
        Some((of_months + ms) as f64)
    }

    fn date(&self) -> Option<(NaiveDateTime, bool)> {
        match self {
            Self::Date(date, time) => Some((*date, *time)),
            Self::Relative(date) => Some((*date, true)),
            Self::Text(text) => read_date(text)?.date(),
            _ => None,
        }
    }

    /// As a number, for what the original compares loosely.
    fn loose(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Bool(on) => Some(f64::from(u8::from(*on))),
            Self::Text(text) if text.trim().is_empty() => Some(0.),
            Self::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    /// For the order of a list or of the rows of a view. What is empty has no order.
    pub fn order(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Duration(..), Self::Duration(..)) => self.milliseconds().partial_cmp(&other.milliseconds()).unwrap_or(Ordering::Equal),
            (Self::Bool(false), _) if !matches!(other, Self::Bool(_)) => compare_names("", &other.text()),
            (_, Self::Bool(false)) if !matches!(self, Self::Bool(_)) => compare_names(&self.text(), ""),
            _ => match (self.date(), other.date()) {
                (Some((a, _)), Some((b, _))) => a.cmp(&b),
                _ => compare_names(&self.text(), &other.text()),
            },
        }
    }
}

impl<'a> Scope<'a> {
    /// The path in the vault of one of its files.
    fn place(&self, path: &Path) -> String {
        // `this` may be a file that the index does not have.
        let name = || path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.index.node(path).map_or_else(name, |node| node.relative_path.to_string_lossy().replace('\\', "/"))
    }

    pub fn file_value(&self, path: &Path) -> Value {
        Value::File(path.into(), self.place(path))
    }

    /// The file that a value goes to.
    pub fn goal(&self, value: &Value) -> Option<PathBuf> {
        let resolve = |target: &str| self.index.resolve_from(self.file, target).map(|node| node.path.clone());
        match value {
            Value::File(path, _) => Some(path.clone()),
            Value::Link(target, _) => resolve(target),
            Value::Text(text) => match value_link(text) {
                Some(link) => resolve(&link.target),
                None => resolve(text),
            },
            _ => None,
        }
    }

    fn same(&self, a: &Value, b: &Value) -> bool {
        use Value::*;
        match (a, b) {
            (Null, Null) => true,
            (Null, _) | (_, Null) => false,
            (Text(a), Text(b)) | (Html(a), Html(b)) | (Icon(a), Icon(b)) | (Image(a), Image(b)) | (Image(a), Text(b)) | (Text(a), Image(b)) => a == b,
            (Tag(a), Tag(b) | Text(b)) | (Text(b), Tag(a)) => a.eq_ignore_ascii_case(b.trim_start_matches('#')),
            (Url(a, _), Url(b, _) | Text(b)) | (Text(b), Url(a, _)) => a == b,
            (List(a), List(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.same(a, b)),
            (Object(_), Object(_)) => a.text() == b.text(),
            (Link(..) | File(..), Link(..) | File(..) | Text(_)) | (Text(_), Link(..) | File(..)) => match (self.goal(a), self.goal(b)) {
                (Some(a), Some(b)) => a == b,
                (None, None) => a.text().trim_matches(['[', ']']).split('|').next() == b.text().trim_matches(['[', ']']).split('|').next(),
                _ => false,
            },
            (Duration(..), Duration(..)) => a.milliseconds() == b.milliseconds(),
            (Duration(..), Text(text)) | (Text(text), Duration(..)) => {
                let duration = if matches!(a, Duration(..)) { a } else { b };
                read_duration(text).is_some_and(|(months, ms)| Duration(months, ms).milliseconds() == duration.milliseconds())
            }
            (Date(..) | Relative(_), _) | (_, Date(..) | Relative(_)) => match (a.date(), b.date()) {
                (Some((a, true)), Some((b, true))) => a == b,
                (Some((a, _)), Some((b, _))) => a.date() == b.date(),
                _ => false,
            },
            _ => a.loose().zip(b.loose()).is_some_and(|(a, b)| a == b),
        }
    }

    fn compare(&self, sign: &str, a: &Value, b: &Value) -> Value {
        let order = match (a, b) {
            (Value::Null, _) | (_, Value::Null) => return Value::Null,
            (Value::Text(a), Value::Text(b)) => Some(a.encode_utf16().cmp(b.encode_utf16())),
            (Value::Duration(..), Value::Duration(..)) => a.milliseconds().partial_cmp(&b.milliseconds()),
            (Value::Date(..) | Value::Relative(_), _) | (_, Value::Date(..) | Value::Relative(_)) => a.date().zip(b.date()).map(|((a, _), (b, _))| a.cmp(&b)),
            _ => a.loose().zip(b.loose()).and_then(|(a, b)| a.partial_cmp(&b)),
        };
        Value::Bool(order.is_some_and(|order| match sign {
            "<" => order.is_lt(),
            "<=" => order.is_le(),
            ">" => order.is_gt(),
            _ => order.is_ge(),
        }))
    }

    fn arithmetic(&self, sign: &str, a: Value, b: Value) -> Answer {
        use Value::*;
        let wrong = format!("Invalid operator between {} and {}", a.kind(), b.kind());
        // A length of time that is written after a date.
        let written = match (&a, &b) {
            (Date(..) | Relative(_), Text(text)) => read_duration(text),
            (_, Duration(months, ms)) => Some((*months, *ms)),
            _ => None,
        };
        if let (Some((date, time)), Some((months, ms)), true, false) = (a.date(), written, matches!(sign, "+" | "-"), matches!(a, Text(_))) {
            let by = if sign == "+" { (months, ms) } else { (-months, -ms) };
            return Ok(later(date, by).map_or(Null, |date| Date(date, time || ms % DAY != 0)));
        }
        Ok(match (sign, a, b) {
            ("+", Null, text @ (Text(_) | Html(_))) | ("+", text @ (Text(_) | Html(_)), Null) => text,
            (_, Null, _) | (_, _, Null) => Null,
            ("+", a, b) if matches!(a, Text(_) | Html(_)) || matches!(b, Text(_) | Html(_)) => Text(a.text() + &b.text()),
            ("+", List(mut a), List(b)) => {
                a.extend(b);
                List(a)
            }
            ("+", Duration(a, x), Duration(b, y)) => Duration(a + b, x.saturating_add(y)),
            ("-", Duration(a, x), Duration(b, y)) => Duration(a - b, x.saturating_sub(y)),
            ("*", Duration(a, x), Number(by)) => Duration((f64::from(a) * by) as i32, (x as f64 * by) as i64),
            ("/", Duration(a, x), Number(by)) => Duration((f64::from(a) / by) as i32, (x as f64 / by) as i64),
            ("-", a @ (Date(..) | Relative(_)), b @ (Date(..) | Relative(_))) => {
                let ((a, _), (b, _)) = a.date().zip(b.date()).ok_or(wrong)?;
                Duration(0, (a - b).num_milliseconds())
            }
            (sign, Number(a), Number(b)) => Number(match sign {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" => a / b,
                _ => a % b,
            }),
            _ => return Err(wrong),
        })
    }

    pub fn eval(&self, expr: &Expr) -> Answer {
        Ok(match expr {
            Expr::Null => Value::Null,
            Expr::Bool(on) => Value::Bool(*on),
            Expr::Number(number) => Value::Number(*number),
            Expr::Text(text) => Value::Text(text.clone()),
            Expr::Regex(regex, all) => Value::Regex(regex.clone(), *all),
            Expr::List(items) => Value::List(items.iter().map(|item| self.eval(item)).collect::<Result<_, _>>()?),
            Expr::Name(name) => match name.as_str() {
                "file" => self.file_value(self.file),
                "this" => self.file_value(self.this),
                "note" => self.note(self.file),
                _ => match self.inner.iter().find(|(known, _)| known == name) {
                    Some((_, value)) => value.clone(),
                    None => self.property(self.file, name),
                },
            },
            Expr::Field(of, name) => match &**of {
                Expr::Name(place) if place == "formula" => self.formula(name)?,
                Expr::Name(place) if place == "note" => self.property(self.file, name),
                of => self.field(self.eval(of)?, name)?,
            },
            Expr::At(of, at) => {
                let at = self.eval(at)?;
                match (&**of, &at) {
                    (Expr::Name(place), Value::Text(name)) if place == "formula" => return self.formula(name),
                    (Expr::Name(place), Value::Text(name)) if place == "note" => return Ok(self.property(self.file, name)),
                    _ => {}
                }
                match (self.eval(of)?, at) {
                    (Value::Null, _) => Value::Null,
                    (Value::List(values), Value::Number(at)) => {
                        let at = if at < 0. { at + values.len() as f64 } else { at };
                        if at.fract() == 0. && at >= 0. { values.into_iter().nth(at as usize).unwrap_or_default() } else { Value::Null }
                    }
                    (Value::Text(text), Value::Number(at)) => {
                        let units: Vec<u16> = text.encode_utf16().collect();
                        Value::Text(units.get(at as usize).filter(|_| at >= 0.).map_or(String::new(), |unit| String::from_utf16_lossy(&[*unit])))
                    }
                    (Value::Text(_), at) => return Err(format!("String index must be an integer. Got {}", at.kind())),
                    (of @ (Value::Object(_) | Value::File(..)), Value::Text(name)) => self.field(of, &name)?,
                    (_, at) => return Err(format!("Imposible acceder al índice {} de un valor que no es un arreglo", at.text())),
                }
            }
            Expr::Not(of) => match self.eval(of)? {
                Value::Null => Value::Null,
                value => Value::Bool(!value.is_true()),
            },
            Expr::Negative(of) => match self.eval(of)? {
                Value::Null => Value::Null,
                Value::Number(number) => Value::Number(-number),
                value => return Err(format!("Unable to negate {}", value.text())),
            },
            Expr::Binary("||", a, b) => Value::Bool(self.eval(a)?.is_true() || self.eval(b)?.is_true()),
            Expr::Binary("&&", a, b) => Value::Bool(self.eval(a)?.is_true() && self.eval(b)?.is_true()),
            Expr::Binary(sign, a, b) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                match *sign {
                    "==" => Value::Bool(self.same(&a, &b)),
                    "!=" => Value::Bool(!self.same(&a, &b)),
                    "<" | "<=" | ">" | ">=" => self.compare(sign, &a, &b),
                    _ => self.arithmetic(sign, a, b)?,
                }
            }
            Expr::Call(name, given) => self.call(name, given)?,
            Expr::Method(of, name, given) => {
                let of = self.eval(of)?;
                self.method(of, name, given)?
            }
        })
    }

    pub fn property(&self, path: &Path, name: &str) -> Value {
        let found = self.index.properties_of(path).iter().find(|property| property.key.to_lowercase() == name.to_lowercase());
        found.map_or(Value::Null, |property| Value::of_property(&property.key, &property.value))
    }

    fn note(&self, path: &Path) -> Value {
        let properties = self.index.properties_of(path).iter();
        Value::Object(properties.map(|property| (property.key.clone(), Value::of_property(&property.key, &property.value))).collect())
    }

    pub fn formula(&self, name: &str) -> Answer {
        // One that needs itself never ends.
        if self.depth > 20 {
            return Err("Referencia circular".into());
        }
        let (_, formula) = self.formulas.iter().find(|(known, _)| known == name).ok_or_else(|| format!("Imposible encontrar {name} en tipo Formulas"))?;
        formula.as_ref().map_or(Ok(Value::Null), |formula| Scope { depth: self.depth + 1, inner: &[], ..*self }.eval(formula))
    }

    fn links(&self, path: &Path, embeds: bool) -> Value {
        let text = self.index.note_text(path).unwrap_or_default();
        let embedded = |link: &Wikilink| text[link.range.clone()].starts_with('!') || text[..link.range.start].ends_with('!');
        let links = self.index.outgoing(path).iter().map(|found| &found.link).filter(|link| !embeds || embedded(link));
        Value::List(links.map(|link| Value::Link(link.target.clone(), Some(link.alias.clone().unwrap_or_else(|| link.target.clone())))).collect())
    }

    /// A field of a file, a date or another value.
    pub fn field(&self, of: Value, name: &str) -> Answer {
        let number = |number: u32| Value::Number(number.into());
        Ok(match (&of, name) {
            (Value::Null, _) => Value::Null,
            (Value::Object(values), _) => values.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, value)| value.clone()).unwrap_or_default(),
            (Value::Text(text), "length") => Value::Number(text.encode_utf16().count() as f64),
            (Value::List(values), "length") => Value::Number(values.len() as f64),
            (Value::Date(date, _) | Value::Relative(date), "year") => Value::Number(date.year().into()),
            (Value::Date(date, _) | Value::Relative(date), "month") => number(date.month()),
            (Value::Date(date, _) | Value::Relative(date), "day") => number(date.day()),
            (Value::Date(date, _) | Value::Relative(date), "hour") => number(date.hour()),
            (Value::Date(date, _) | Value::Relative(date), "minute") => number(date.minute()),
            (Value::Date(date, _) | Value::Relative(date), "second") => number(date.second()),
            (Value::Date(date, _) | Value::Relative(date), "millisecond") => number(date.nanosecond() / 1_000_000),
            (Value::Duration(..), "years" | "months" | "weeks" | "days" | "hours" | "minutes" | "seconds" | "milliseconds") => {
                let unit = match name {
                    // As the original counts them; the days of whole months and years are the real ones.
                    "years" => 360. * DAY as f64,
                    "months" => 30. * DAY as f64,
                    "weeks" => 7. * DAY as f64,
                    "days" => DAY as f64,
                    "hours" => 3_600_000.,
                    "minutes" => 60_000.,
                    "seconds" => 1000.,
                    _ => 1.,
                };
                Value::Number(of.milliseconds().unwrap_or(0.) / unit)
            }
            (Value::File(path, place), _) => {
                let text = |part: Option<&std::ffi::OsStr>| Value::Text(part.unwrap_or_default().to_string_lossy().into_owned());
                let note = path.extension().is_some_and(|extension| extension == "md");
                let date = |time: Option<std::time::SystemTime>| time.map_or(Value::Null, |time| Value::Date(DateTime::<Local>::from(time).naive_local(), true));
                match name {
                    "file" => of,
                    "name" => text(if note { path.file_stem() } else { path.file_name() }),
                    "basename" => text(path.file_stem()),
                    "ext" => text(path.extension()),
                    "path" => Value::Text(place.clone()),
                    "folder" => Value::Text(place.rsplit_once('/').map_or("/", |(folder, _)| folder).to_owned()),
                    // shortcut: asks the disk each time, keep it in the index if sorting by size is ever slow.
                    "size" => Value::Number(std::fs::metadata(path).map_or(0, |file| file.len()) as f64),
                    "ctime" => date(self.index.created(path)),
                    "mtime" => date(self.index.modified(path)),
                    "tags" => Value::List(self.index.tags(path).map(|tag| Value::Tag(tag.trim_start_matches('#').to_owned())).collect()),
                    "links" => self.links(path, false),
                    "embeds" => self.links(path, true),
                    "backlinks" => {
                        let sources = self.index.incoming(path).into_iter();
                        Value::List(sources.map(|found| Value::Link(self.place(&found.source.path), Some(found.source.label.clone()))).collect())
                    }
                    "properties" => self.note(path),
                    _ => return Err(format!("Imposible encontrar {name} en tipo File")),
                }
            }
            _ => return Err(format!("Imposible encontrar {name} en tipo {}", of.kind())),
        })
    }

    fn call(&self, name: &str, given: &[Expr]) -> Answer {
        let least = match name {
            "if" => 2,
            "number" | "link" | "list" | "image" | "icon" | "html" | "escapeHTML" | "date" | "duration" | "file" => 1,
            _ => 0,
        };
        let given_all = Given { scope: self, name, exprs: given };
        given_all.at_least(least)?;
        if name == "if" {
            let chosen = given.get(if self.eval(&given[0])?.is_true() { 1 } else { 2 });
            return chosen.map_or(Ok(Value::Null), |chosen| self.eval(chosen));
        }
        let first = || self.eval(&given[0]);
        let text = |parameter: &str| given_all.text(0, parameter);
        Ok(match name {
            "now" => Value::Date(self.now, true),
            "today" => Value::Date(self.now.date().into(), false),
            // The sort of the rows asks more than once, and has to hear the same.
            "random" => {
                use std::hash::{Hash, Hasher};
                let mut hash = std::hash::DefaultHasher::new();
                (self.file, self.now).hash(&mut hash);
                Value::Number((hash.finish() >> 11) as f64 / (1u64 << 53) as f64)
            }
            "max" | "min" => {
                let mut best = f64::NAN;
                for given in given {
                    match self.eval(given)? {
                        Value::Number(number) => best = if name == "max" { best.max(number) } else { best.min(number) },
                        Value::Null => return Ok(Value::Null),
                        other => return Err(wrong_type(name, "inputs", "Number", &other)),
                    }
                }
                if given.is_empty() { Value::Null } else { Value::Number(best) }
            }
            "number" => match first()? {
                Value::Null => Value::Null,
                Value::Text(text) => {
                    // The original reads as much as looks like a number.
                    let trimmed = text.trim();
                    let end = (1..=trimmed.len()).rev().filter(|end| trimmed.is_char_boundary(*end)).find(|end| trimmed[..*end].parse::<f64>().is_ok_and(f64::is_finite));
                    Value::Number(end.and_then(|end| trimmed[..end].parse().ok()).ok_or_else(|| format!("Unable to parse \"{text}\" as a number."))?)
                }
                value @ (Value::Date(..) | Value::Relative(_)) => {
                    let date = value.date().and_then(|(date, _)| Local.from_local_datetime(&date).earliest());
                    date.map_or(Value::Null, |date| Value::Number(date.timestamp_millis() as f64))
                }
                value => Value::Number(value.loose().ok_or_else(|| format!("Unable to convert \"{}\" to a number.", value.kind()))?),
            },
            "date" => match first()? {
                Value::Null => Value::Null,
                value => match value.date() {
                    Some((date, time)) => Value::Date(date, time),
                    None if matches!(value, Value::Text(_)) => Value::Null,
                    None => return Err(wrong_type(name, "input", "String", &value)),
                },
            },
            "duration" => read_duration(&text("value")?).map_or(Value::Null, |(months, ms)| Value::Duration(months, ms)),
            "list" => match first()? {
                value @ (Value::List(_) | Value::Null) => value,
                value => Value::List(vec![value]),
            },
            "link" => {
                let shown = given.get(1).map(|shown| self.eval(shown)).transpose()?.filter(|shown| !matches!(shown, Value::Null)).map(|shown| shown.text());
                match first()? {
                    Value::Null => Value::Null,
                    Value::Text(text) if text.contains("://") => Value::Url(text, shown),
                    Value::Text(text) => match value_link(&text) {
                        Some(link) => Value::Link(link.target, shown.or(link.alias)),
                        None => Value::Link(text, shown),
                    },
                    Value::File(_, place) => Value::Link(place, shown),
                    Value::Link(target, alias) => Value::Link(target, shown.or(alias)),
                    Value::Url(url, alias) => Value::Url(url, shown.or(alias)),
                    other => return Err(wrong_type(name, "path", "String", &other)),
                }
            }
            "file" => {
                let value = first()?;
                self.goal(&value).map_or(Value::Null, |path| self.file_value(&path))
            }
            "image" => match first()? {
                Value::Null => Value::Null,
                value @ (Value::Link(..) | Value::File(..)) => Value::Image(self.goal(&value).map_or_else(|| value.text(), |path| self.place(&path))),
                value => Value::Image(value.text()),
            },
            "icon" => Value::Icon(text("name")?),
            "html" => Value::Html(text("html")?),
            "escapeHTML" => {
                let text = text("html")?;
                Value::Text(text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#039;"))
            }
            _ => return Err(format!("Imposible encontrar la función  \"{name}\"")),
        })
    }

    fn method(&self, of: Value, name: &str, given: &[Expr]) -> Answer {
        let all = Given { scope: self, name, exprs: given };
        let unknown = || format!("Imposible encontrar la función \"{name}\" en el tipo {}", of.kind());
        match name {
            "isEmpty" => return Ok(Value::Bool(of.is_empty())),
            "isTruthy" => return Ok(Value::Bool(of.is_true())),
            "toString" => return Ok(Value::Text(of.text())),
            "isType" => return Ok(Value::Bool(all.text(0, "type")?.eq_ignore_ascii_case(of.kind()))),
            _ => {}
        }
        let any = |test: &dyn Fn(&Value) -> bool| -> Answer {
            let values = given.iter().map(|given| self.eval(given)).collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Bool(if name == "containsAll" { values.iter().all(test) } else { values.iter().any(test) }))
        };
        if name == "contains" {
            all.at_least(1)?;
        }
        Ok(match &of {
            Value::Null => Value::Null,
            Value::Number(number) => match name {
                "abs" => Value::Number(number.abs()),
                "ceil" => Value::Number(number.ceil()),
                "floor" => Value::Number(number.floor()),
                "round" => match given.is_empty() || all.number(0, "digits")? <= 0. {
                    true => Value::Number((number + 0.5).floor()),
                    false => Value::Number(fixed(*number, all.number(0, "digits")? as usize).parse().unwrap_or(*number)),
                },
                "toFixed" => Value::Text(fixed(*number, all.number(0, "precision")?.max(0.) as usize)),
                _ => return Err(unknown()),
            },
            Value::Text(text) => match name {
                "contains" | "containsAll" | "containsAny" => {
                    let text = text.to_lowercase();
                    any(&|value| text.contains(&value.text().to_lowercase()))?
                }
                "startsWith" => Value::Bool(text.starts_with(&all.text(0, "query")?)),
                "endsWith" => Value::Bool(text.ends_with(&all.text(0, "query")?)),
                "lower" => Value::Text(text.to_lowercase()),
                "title" => Value::Text(title(text)),
                "trim" => Value::Text(text.trim().into()),
                "reverse" => Value::Text(text.chars().rev().collect()),
                "repeat" => {
                    let count = all.number(0, "count")?.max(0.) as usize;
                    // A wrong number must not fill the memory.
                    if count.saturating_mul(text.len()) > 1_000_000 {
                        return Err("Invalid string length".into());
                    }
                    Value::Text(text.repeat(count))
                }
                "slice" => {
                    let units: Vec<u16> = text.encode_utf16().collect();
                    let end = (given.len() > 1).then(|| all.number(1, "end")).transpose()?;
                    Value::Text(String::from_utf16_lossy(&units[part(units.len(), all.number(0, "start")?, end)]))
                }
                "split" => {
                    all.at_least(1)?;
                    let parts: Vec<String> = match self.eval(&given[0])? {
                        Value::Regex(regex, _) => regex.split(text).map(str::to_owned).collect(),
                        sign if sign.text().is_empty() => text.chars().map(String::from).collect(),
                        sign => text.split(&sign.text()).map(str::to_owned).collect(),
                    };
                    let most = if given.len() > 1 { all.number(1, "limit")?.max(0.) as usize } else { usize::MAX };
                    Value::List(parts.into_iter().take(most).map(Value::Text).collect())
                }
                "replace" => {
                    all.at_least(2)?;
                    let by = all.text(1, "replacement")?;
                    Value::Text(match self.eval(&given[0])? {
                        Value::Regex(regex, every) => {
                            let mut parts = by.split('$');
                            let mut by = parts.next().unwrap_or_default().to_owned();
                            for part in parts {
                                let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                                by += &match part.strip_prefix('&') {
                                    Some(rest) => format!("${{0}}{rest}"),
                                    None if digits > 0 => format!("${{{}}}{}", &part[..digits], &part[digits..]),
                                    None => format!("$${part}"),
                                };
                            }
                            regex.replacen(text, usize::from(!every), by.as_str()).into_owned()
                        }
                        sign => text.replace(&sign.text(), &by),
                    })
                }
                _ => return Err(unknown()),
            },
            Value::List(values) => {
                let inner = |inner: &[(&'static str, Value)]| Scope { inner, ..*self }.eval(&given[0]);
                let numbers = || values.iter().filter_map(|value| if let Value::Number(number) = value { Some(*number) } else { None });
                let number = |found: Option<f64>| found.map_or(Value::Null, Value::Number);
                match name {
                    "contains" | "containsAll" | "containsAny" => any(&|value| values.iter().any(|known| self.same(known, value)))?,
                    "reverse" => Value::List(values.iter().rev().cloned().collect()),
                    "sort" | "unique" => {
                        let mut values = values.clone();
                        values.sort_by(Value::order);
                        if name == "unique" {
                            values.dedup_by(|a, b| a.kind() == b.kind() && self.same(a, b));
                        }
                        Value::List(values)
                    }
                    "flat" => Value::List(values.iter().cloned().flat_map(|value| if let Value::List(inside) = value { inside } else { vec![value] }).collect()),
                    "slice" => {
                        let end = (given.len() > 1).then(|| all.number(1, "end")).transpose()?;
                        Value::List(values[part(values.len(), all.number(0, "start")?, end)].to_vec())
                    }
                    "join" => {
                        let sign = all.text(0, "separator")?;
                        Value::Text(values.iter().map(Value::text).collect::<Vec<_>>().join(&sign))
                    }
                    "sum" => number(numbers().reduce(|a, b| a + b)),
                    "mean" => number(numbers().reduce(|a, b| a + b).map(|sum| sum / numbers().count() as f64)),
                    "min" => number(numbers().reduce(f64::min)),
                    "max" => number(numbers().reduce(f64::max)),
                    "map" | "filter" => {
                        all.at_least(1)?;
                        let mut out = Vec::new();
                        for (at, value) in values.iter().enumerate() {
                            let found = inner(&[("value", value.clone()), ("index", Value::Number(at as f64))])?;
                            match found {
                                found if name == "filter" => out.extend(found.is_true().then(|| value.clone())),
                                found => out.push(found),
                            }
                        }
                        Value::List(out)
                    }
                    "reduce" => {
                        all.at_least(2)?;
                        let mut acc = self.eval(&given[1])?;
                        for (at, value) in values.iter().enumerate() {
                            acc = inner(&[("value", value.clone()), ("index", Value::Number(at as f64)), ("acc", acc)])?;
                        }
                        acc
                    }
                    _ => return Err(unknown()),
                }
            }
            Value::Date(date, _) | Value::Relative(date) => match name {
                "date" => Value::Date(date.date().and_time(NaiveTime::MIN), false),
                "time" => Value::Text(date.format("%H:%M:%S").to_string()),
                "relative" => Value::Relative(*date),
                "format" => {
                    let format = all.text(0, "format")?;
                    Local.from_local_datetime(date).earliest().map_or(Value::Null, |date| Value::Text(format_date(date, &format)))
                }
                _ => return Err(unknown()),
            },
            Value::Object(values) => match name {
                "keys" => Value::List(values.iter().map(|(name, _)| Value::Text(name.clone())).collect()),
                "values" => Value::List(values.iter().map(|(_, value)| value.clone()).collect()),
                _ => return Err(unknown()),
            },
            Value::Link(..) => match name {
                "asFile" => self.goal(&of).map_or(Value::Null, |path| self.file_value(&path)),
                "linksTo" => {
                    all.at_least(1)?;
                    let goal = self.goal(&self.eval(&given[0])?);
                    Value::Bool(goal.is_some() && self.goal(&of) == goal)
                }
                _ => return Err(unknown()),
            },
            Value::Regex(regex, _) if name == "matches" => Value::Bool(regex.is_match(&all.text(0, "value")?)),
            Value::File(path, place) => match name {
                "asLink" => {
                    let shown = (!given.is_empty()).then(|| all.text(0, "display")).transpose()?;
                    Value::Link(place.clone(), shown)
                }
                "hasLink" => {
                    all.at_least(1)?;
                    let goal = self.goal(&self.eval(&given[0])?);
                    Value::Bool(goal.is_some() && self.index.outgoing(path).iter().any(|link| link.resolved_path == goal))
                }
                "hasProperty" => {
                    let name = all.text(0, "name")?;
                    Value::Bool(self.index.properties_of(path).iter().any(|property| property.key == name))
                }
                "hasTag" => {
                    all.at_least(1)?;
                    any(&|value| {
                        let wanted = value.text().trim_start_matches('#').to_lowercase();
                        // One that holds others counts for them.
                        self.index.tags(path).map(|tag| tag.trim_start_matches('#').to_lowercase()).any(|tag| tag.strip_prefix(&wanted).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
                    })?
                }
                "inFolder" => {
                    let folder = all.text(0, "folder")?;
                    Value::Bool(folder.trim_matches('/').is_empty() || place.starts_with(&format!("{}/", folder.trim_matches('/'))))
                }
                _ => return Err(unknown()),
            },
            _ => return Err(unknown()),
        })
    }
}

fn wrong_type(function: &str, parameter: &str, wanted: &str, given: &Value) -> String {
    format!("Error de tipo en \"{function}\", parámetro \"{parameter}\". Se esperaba {wanted}, se proporcionó {}.", given.kind())
}

/// What a function is called with.
struct Given<'a> {
    scope: &'a Scope<'a>,
    name: &'a str,
    exprs: &'a [Expr],
}

impl Given<'_> {
    fn at_least(&self, count: usize) -> Result<(), String> {
        let enough = self.exprs.len() >= count;
        enough.then_some(()).ok_or_else(|| format!("Imposible llamar la función \"{}\", argumentos insuficientes.", self.name))
    }

    fn text(&self, at: usize, parameter: &str) -> Result<String, String> {
        self.at_least(at + 1)?;
        match self.scope.eval(&self.exprs[at])? {
            Value::Text(text) => Ok(text),
            // What a link or a tag says is a text too.
            value @ (Value::Link(..) | Value::Url(..) | Value::Tag(_) | Value::File(..)) => Ok(value.text()),
            value => Err(wrong_type(self.name, parameter, "String", &value)),
        }
    }

    fn number(&self, at: usize, parameter: &str) -> Result<f64, String> {
        self.at_least(at + 1)?;
        match self.scope.eval(&self.exprs[at])? {
            Value::Number(number) => Ok(number),
            value => Err(wrong_type(self.name, parameter, "Number", &value)),
        }
    }
}
