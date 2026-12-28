//! Dates edited by parts, as the original does (Fase 5 spec, "Campo de fecha").

use chrono::{Datelike, NaiveDate};

use super::properties::iso_date;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Piece {
    Day,
    Month,
    Year,
    /// Whether it goes from 1 to 12.
    Hour(bool),
    Minute,
    Half,
}

impl Piece {
    fn range(self) -> (u32, u32) {
        match self {
            Self::Day => (1, 31),
            Self::Month => (1, 12),
            Self::Year => (1, 9999),
            Self::Hour(true) => (1, 12),
            Self::Hour(false) => (0, 23),
            Self::Minute => (0, 59),
            Self::Half => (0, 1),
        }
    }

    /// What it shows without a value, and what comes after it.
    fn around(self) -> (&'static str, &'static str) {
        match self {
            Self::Day => ("dd", "/"),
            Self::Month => ("mm", "/"),
            Self::Year => ("aaaa", ", "),
            Self::Hour(_) => ("--", ":"),
            Self::Minute => ("--", " "),
            Self::Half => ("---", ""),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct DateField {
    parts: Vec<(Piece, Option<u32>)>,
    /// The part being edited; one past the last is the calendar button.
    at: usize,
    typed: u32,
    pub changed: bool,
}

/// How the region of the system writes the time.
fn twelve_hours() -> bool {
    // shortcut: only Spain is told apart; read the regional formats if there are more languages.
    let region = ["LC_ALL", "LC_TIME", "LANG"].into_iter().find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    !region.is_some_and(|region| region.starts_with("es_ES"))
}

impl DateField {
    pub fn new(iso: &str, time: bool) -> Self {
        Self::with(iso, time, twelve_hours())
    }

    fn with(iso: &str, time: bool, twelve: bool) -> Self {
        let iso = if iso.get(..10).is_some_and(iso_date) { iso } else { "" };
        let number = |from: usize, to: usize| iso.get(from..to).and_then(|text| text.parse::<u32>().ok());
        let mut parts = vec![(Piece::Day, number(8, 10)), (Piece::Month, number(5, 7)), (Piece::Year, number(0, 4))];
        if time {
            let hour = number(11, 13).filter(|hour| *hour < 24);
            let shown = hour.map(|hour| if twelve { (hour + 11) % 12 + 1 } else { hour });
            parts.extend([(Piece::Hour(twelve), shown), (Piece::Minute, number(14, 16).filter(|minute| *minute < 60))]);
            if twelve {
                parts.push((Piece::Half, hour.map(|hour| hour / 12)));
            }
        }
        Self { parts, at: 0, typed: 0, changed: false }
    }

    fn get(&self, wanted: Piece) -> Option<u32> {
        let (piece, value) = self.parts.iter().find(|(piece, _)| *piece == wanted)?;
        value.filter(|value| (piece.range().0..=piece.range().1).contains(value))
    }

    pub fn day(&self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.get(Piece::Year)? as i32, self.get(Piece::Month)?, self.get(Piece::Day)?)
    }

    /// What is stored; nothing unless every part is there and the day exists.
    pub fn value(&self) -> Option<String> {
        let day = self.day()?.format("%Y-%m-%d");
        if self.parts.len() == 3 {
            return Some(day.to_string());
        }
        let hour = match self.get(Piece::Hour(true)) {
            Some(hour) => hour % 12 + 12 * self.get(Piece::Half)?,
            None => self.get(Piece::Hour(false))?,
        };
        Some(format!("{day}T{hour:02}:{:02}:00", self.get(Piece::Minute)?))
    }

    /// The text of each part, whether it has a value, whether it is being edited, and what follows.
    pub fn shown(&self) -> Vec<(String, bool, bool, &'static str)> {
        let last = self.parts.len() - 1;
        let shown = |(at, (piece, value)): (usize, &(Piece, Option<u32>))| {
            let (hint, after) = piece.around();
            let text = match (piece, value) {
                (_, None) => hint.to_owned(),
                (Piece::Half, Some(half)) => ["a.m.", "p.m."][*half as usize].to_owned(),
                (Piece::Year, Some(year)) => format!("{year:04}"),
                (_, Some(value)) => format!("{value:02}"),
            };
            (text, value.is_some(), at == self.at, if at == last { "" } else { after })
        };
        self.parts.iter().enumerate().map(shown).collect()
    }

    pub fn on_button(&self) -> bool {
        self.at == self.parts.len()
    }

    /// Leaves the part being typed with a value that it can have.
    pub fn select(&mut self, at: usize) {
        if self.typed > 0 && let Some((piece, Some(value))) = self.parts.get_mut(self.at) {
            *value = (*value).clamp(piece.range().0, piece.range().1);
        }
        self.typed = 0;
        self.at = at.min(self.parts.len());
    }

    /// Goes to the next part or to the one before; `false` when there is none.
    pub fn go(&mut self, back: bool) -> bool {
        let to = if back { self.at.checked_sub(1) } else { Some(self.at + 1).filter(|to| *to <= self.parts.len()) };
        self.select(to.unwrap_or(self.at));
        to.is_some()
    }

    fn put(&mut self, value: Option<u32>) {
        self.parts[self.at].1 = value;
        self.changed = true;
    }

    fn step(&mut self, up: bool) {
        self.select(self.at);
        let (piece, value) = self.parts[self.at];
        let (low, high) = piece.range();
        self.put(Some(match value {
            None if up && piece == Piece::Year => chrono::Local::now().year() as u32,
            None => if up { low } else { high },
            Some(value) if up => if value >= high { low } else { value + 1 },
            Some(value) => if value <= low { high } else { value - 1 },
        }));
    }

    pub fn type_text(&mut self, text: &str) {
        for typed in text.chars() {
            let Some(&(piece, value)) = self.parts.get(self.at) else { return };
            if piece == Piece::Half {
                match typed.to_ascii_lowercase() {
                    'a' => self.put(Some(0)),
                    'p' => self.put(Some(1)),
                    _ => {}
                }
                continue;
            }
            let Some(digit) = typed.to_digit(10) else { continue };
            let before = value.filter(|_| self.typed > 0).unwrap_or(0);
            let number = (before * 10 + digit) % 10_000;
            self.put(Some(number));
            self.typed += 1;
            // The year may always have one more digit.
            if piece != Piece::Year && (self.typed == 2 || number * 10 > piece.range().1) {
                self.select((self.at + 1).min(self.parts.len() - 1));
            }
        }
    }

    /// Puts a whole date in place of this one.
    pub fn paste(&mut self, text: &str) {
        let time = self.parts.len() > 3;
        let twelve = self.parts.iter().any(|(piece, _)| *piece == Piece::Half);
        let pasted = Self::with(text.trim(), time, twelve);
        if pasted.value().is_some() {
            self.parts = pasted.parts;
            (self.typed, self.changed) = (0, true);
        }
    }

    /// Whether the key is one of its own.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "left" => _ = self.go(true),
            "right" if self.at + 1 < self.parts.len() => _ = self.go(false),
            "right" | "home" | "end" => {}
            _ if self.on_button() => return false,
            "up" | "down" => self.step(key == "up"),
            "backspace" | "delete" => {
                self.typed = 0;
                self.put(None);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(field: &DateField) -> String {
        field.shown().into_iter().map(|(text, _, on, after)| if on { format!("[{text}]{after}") } else { text + after }).collect()
    }

    /// Runs keys, with digits in between, and tells what is shown and stored.
    fn run(field: &mut DateField, keys: &str) -> (String, String) {
        for key in keys.split(' ') {
            if !field.key(key) {
                field.type_text(key);
            }
        }
        (text(field), field.value().unwrap_or_default())
    }

    #[test]
    fn the_parts_of_a_date_behave_as_measured_in_the_original() {
        let new = || DateField::with("2026-01-15", false, true);
        let is = |keys: &str, shown: &str, stored: &str| assert_eq!(run(&mut new(), keys), (shown.into(), stored.into()), "{keys}");
        is("7", "07/[01]/2026", "2026-01-07");
        is("7 3 down", "07/03/[2025]", "2025-03-07");
        is("right 1", "15/[01]/2026", "2026-01-15");
        is("right 12 1999", "15/12/[1999]", "1999-12-15");
        is("1 right 0", "01/[00]/2026", "");
        is("1 right 00", "01/01/[2026]", "2026-01-01");
        is("right right 20", "15/01/[0020]", "0020-01-15");
        is("right right 20251", "15/01/[0251]", "0251-01-15");
        is("35", "31/[01]/2026", "2026-01-31");
        is("31 up", "31/[02]/2026", "");
        is("right down down", "15/[11]/2026", "2026-11-15");
        is("backspace right backspace right backspace", "dd/mm/[aaaa]", "");
        is("right right backspace down", "15/01/[9999]", "9999-01-15");
        is("right right right left home", "15/[01]/2026", "2026-01-15");
    }

    #[test]
    fn the_time_has_its_half_of_the_day() {
        let new = |time: &str| DateField::with(&format!("2026-01-15T{time}:00"), true, true);
        assert_eq!(text(&new("00:34")), "[15]/01/2026, 12:34 a.m.");
        assert_eq!(new("00:34").value().unwrap(), "2026-01-15T00:34:00");
        let mut field = new("09:30");
        let shown = "15/01/2026, 12:34 [a.m.]".to_owned();
        assert_eq!(run(&mut field, "right right right 1234 5"), (shown, "2026-01-15T00:34:00".into()));
        assert_eq!(run(&mut field, "p").1, "2026-01-15T12:34:00");
        assert_eq!(run(&mut field, "backspace"), ("15/01/2026, 12:34 [---]".into(), String::new()));
        assert_eq!(run(&mut field, "down").1, "2026-01-15T12:34:00");
        let whole = DateField::with("2026-01-15T21:05:00", true, false);
        assert_eq!((text(&whole), whole.value().unwrap()), ("[15]/01/2026, 21:05".into(), "2026-01-15T21:05:00".into()));
    }

    #[test]
    fn only_a_whole_date_is_pasted() {
        let mut field = DateField::with("hola", false, true);
        assert_eq!(text(&field), "[dd]/mm/aaaa");
        field.paste("mañana");
        assert!(!field.changed);
        field.paste("2024-02-29\n");
        assert_eq!(field.value().unwrap(), "2024-02-29");
    }
}
