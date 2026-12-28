//! What a view says of a whole column, under it and over each group (Fase 2 spec, «Bases»).

use std::collections::BTreeSet;

use super::Value;
use super::edit::{Kind, same_property};
use super::table::OpenBase;
use rustdian_core::knowledge::PropertyValue;

/// The ones that a column of a kind can have.
pub fn choices(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Number => &["Average", "Empty", "Filled", "Max", "Median", "Min", "Range", "Stddev", "Sum", "Unique"],
        Kind::Date => &["Earliest", "Empty", "Filled", "Latest", "Range", "Unique"],
        Kind::Check => &["Checked", "Empty", "Filled", "Unchecked", "Unique"],
        _ => &["Empty", "Filled", "Unique"],
    }
}

/// As Spanish writes it, with two decimals at most.
fn number(value: f64) -> String {
    let text = format!("{:.2}", value.abs());
    let (whole, rest) = text.split_once('.').expect("it has two decimals");
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if whole.len() > 4 && at > 0 && (whole.len() - at) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    let rest = rest.trim_end_matches('0');
    let sign = if value < 0. && (whole != "0" || !rest.is_empty()) { "-" } else { "" };
    if rest.is_empty() { format!("{sign}{grouped}") } else { format!("{sign}{grouped},{rest}") }
}

/// What a summary says of the values of a column; none when there is nothing to say.
pub fn summary(name: &str, values: &[Value]) -> Option<String> {
    let filled: Vec<&Value> = values.iter().filter(|value| !value.is_empty()).collect();
    if filled.is_empty() {
        return None;
    }
    let count = |count: usize| Some(number(count as f64));
    let mut numbers: Vec<f64> = filled.iter().filter_map(|value| if let Value::Number(number) = value { Some(*number) } else { None }).collect();
    numbers.sort_by(f64::total_cmp);
    let mut dates: Vec<_> = filled.iter().filter_map(|value| if let Value::Date(date, _) = value { Some(*date) } else { None }).collect();
    dates.sort();
    let sum: f64 = numbers.iter().sum();
    let (first, last) = (numbers.first().copied(), numbers.last().copied());
    let checks = |on: bool| filled.iter().filter(|value| matches!(value, Value::Bool(is) if *is == on)).count();
    match name {
        "Empty" => count(values.len() - filled.len()),
        "Filled" => count(filled.len()),
        // All the empty ones are the same.
        "Unique" => count(filled.iter().map(|value| value.text()).collect::<BTreeSet<_>>().len() + usize::from(filled.len() < values.len())),
        "Checked" => count(checks(true)),
        "Unchecked" => count(checks(false)),
        "Earliest" => dates.first().map(|date| Value::Date(*date, true).text()),
        "Latest" => dates.last().map(|date| Value::Date(*date, true).text()),
        "Range" if !dates.is_empty() => Some(Value::Duration(0, (*dates.last()? - *dates.first()?).num_milliseconds()).text()),
        "Range" => Some(number(last? - first?)),
        "Sum" => first.map(|_| number(sum)),
        "Min" => first.map(number),
        "Max" => last.map(number),
        // The original counts the empty ones as zeros here, and only here.
        "Average" => first.map(|_| number(sum / values.len() as f64)),
        "Median" => {
            let half = numbers.len() / 2;
            first.map(|_| number(if numbers.len() % 2 == 0 { (numbers[half - 1] + numbers[half]) / 2. } else { numbers[half] }))
        }
        "Stddev" => {
            let mean = sum / numbers.len() as f64;
            first.map(|_| number((numbers.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / numbers.len() as f64).sqrt()))
        }
        _ => None,
    }
}

impl OpenBase {
    /// The summary that a column has.
    pub fn summary_of(&self, column: &str) -> Option<String> {
        let chosen = self.base.raw.get("views")?.get(self.view)?.get("summaries")?.as_mapping()?;
        chosen.iter().find(|(known, _)| known.as_str().is_some_and(|known| same_property(known, column))).and_then(|(_, name)| PropertyValue::as_str(name)).map(str::to_owned)
    }

    pub fn column_values<'a>(&self, files: impl Iterator<Item = &'a std::path::PathBuf>, column: &str) -> Vec<Value> {
        files.map(|file| self.base.cell(&self.base.scope(&self.index, &self.path, file, self.now), column).unwrap_or(Value::Null)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summaries_say_what_the_original_says() {
        let mut values = vec![Value::Null; 9];
        values.extend([Value::Number(3.), Value::Number(10.)]);
        let said: Vec<_> = choices(Kind::Number).iter().map(|name| summary(name, &values).unwrap()).collect();
        assert_eq!(said, ["1,18", "9", "2", "10", "6,5", "3", "7", "3,5", "13", "3"]);
        assert_eq!(summary("Sum", &[Value::Null]), None);
        assert_eq!([number(12345.678), number(1234.), number(-0.001)], ["12.345,68", "1234", "0"]);
    }
}
