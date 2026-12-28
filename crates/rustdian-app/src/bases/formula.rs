//! The language of the filters and formulas of a base (Fase 2 spec, «Bases»): how it is read.

use rustdian_core::Regex;

#[derive(Debug, Clone)]
pub enum Expr {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    /// With whether it replaces every match.
    Regex(Regex, bool),
    List(Vec<Expr>),
    Name(String),
    Field(Box<Expr>, String),
    At(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Method(Box<Expr>, String, Vec<Expr>),
    Not(Box<Expr>),
    Negative(Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
}

/// From the loosest to the tightest. In each row, the longest signs go first.
const LEVELS: [&[&str]; 6] = [&["||"], &["&&"], &["==", "!="], &["<=", ">=", "<", ">"], &["+", "-"], &["*", "/", "%"]];

struct Reader<'a> {
    rest: &'a str,
    depth: usize,
}

/// A formula, unless it is badly written.
pub fn parse(text: &str) -> Option<Expr> {
    let mut reader = Reader { rest: text, depth: 0 };
    let expr = reader.level(0)?;
    reader.rest.trim_start().is_empty().then_some(expr)
}

impl Reader<'_> {
    fn eat(&mut self, sign: &str) -> bool {
        self.rest = self.rest.trim_start();
        let found = self.rest.strip_prefix(sign);
        self.rest = found.unwrap_or(self.rest);
        found.is_some()
    }

    fn level(&mut self, level: usize) -> Option<Expr> {
        let Some(signs) = LEVELS.get(level) else { return self.unary() };
        let mut left = self.level(level + 1)?;
        while let Some(sign) = signs.iter().find(|sign| self.eat(sign)) {
            left = Expr::Binary(sign, Box::new(left), Box::new(self.level(level + 1)?));
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Expr> {
        // Deep nesting would use up the stack.
        if self.depth > 60 {
            return None;
        }
        self.depth += 1;
        let expr = if self.eat("!") {
            Expr::Not(Box::new(self.unary()?))
        } else if self.eat("-") {
            Expr::Negative(Box::new(self.unary()?))
        } else {
            self.postfix()?
        };
        self.depth -= 1;
        Some(expr)
    }

    fn postfix(&mut self) -> Option<Expr> {
        let mut expr = self.primary()?;
        loop {
            if self.eat(".") {
                let name = self.name()?;
                expr = match self.eat("(") {
                    true => Expr::Method(Box::new(expr), name, self.list(")")?),
                    false => Expr::Field(Box::new(expr), name),
                };
            } else if self.eat("[") {
                let at = self.level(0)?;
                expr = Expr::At(Box::new(expr), Box::new(at));
                self.eat("]").then_some(())?;
            } else {
                return Some(expr);
            }
        }
    }

    fn list(&mut self, end: &str) -> Option<Vec<Expr>> {
        let mut out = Vec::new();
        while !self.eat(end) {
            if !out.is_empty() && !self.eat(",") {
                return None;
            }
            out.push(self.level(0)?);
        }
        Some(out)
    }

    fn name(&mut self) -> Option<String> {
        self.rest = self.rest.trim_start();
        let len = self.rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(len);
        self.rest = rest;
        name.starts_with(|c: char| !c.is_numeric()).then(|| name.to_owned())
    }

    fn primary(&mut self) -> Option<Expr> {
        self.rest = self.rest.trim_start();
        let first = self.rest.chars().next()?;
        match first {
            '(' => {
                self.eat("(");
                let expr = self.level(0)?;
                self.eat(")").then_some(expr)
            }
            '[' => {
                self.eat("[");
                Some(Expr::List(self.list("]")?))
            }
            '"' | '\'' => self.text(first).map(Expr::Text),
            '/' => self.regex(),
            _ if first.is_ascii_digit() || first == '.' => {
                let len = self.rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(self.rest.len());
                // The dot of `2.round()` is not of the number.
                let method = self.rest[len..].starts_with(|c: char| c.is_alphabetic()) && self.rest[..len].ends_with('.');
                let (number, rest) = self.rest.split_at(len - usize::from(method));
                self.rest = rest;
                (!rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')).then(|| number.parse().ok().map(Expr::Number)).flatten()
            }
            _ => {
                let name = self.name()?;
                if self.eat("(") {
                    return Some(Expr::Call(name, self.list(")")?));
                }
                Some(match name.as_str() {
                    "true" => Expr::Bool(true),
                    "false" => Expr::Bool(false),
                    "null" => Expr::Null,
                    _ => Expr::Name(name),
                })
            }
        }
    }

    fn text(&mut self, quote: char) -> Option<String> {
        let mut out = String::new();
        let mut chars = self.rest[1..].char_indices();
        while let Some((at, ch)) = chars.next() {
            match ch {
                _ if ch == quote => {
                    self.rest = &self.rest[at + 2..];
                    return Some(out);
                }
                '\\' => match chars.next()?.1 {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'u' => {
                        let code: String = chars.by_ref().take(4).map(|(_, ch)| ch).collect();
                        out.push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32)?);
                    }
                    other => out.push(other),
                },
                _ => out.push(ch),
            }
        }
        None
    }

    fn regex(&mut self) -> Option<Expr> {
        let body = &self.rest[1..];
        let (mut escaped, mut class) = (false, false);
        let end = body.find(|ch| {
            let ends = ch == '/' && !escaped && !class;
            match ch {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '[' => class = true,
                ']' => class = false,
                _ => {}
            }
            ends
        })?;
        let rest = &body[end + 1..];
        let len = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let flags: String = rest[..len].chars().filter(|flag| "ims".contains(*flag)).collect();
        // `\/` is only a way to write the sign inside.
        let body = body[..end].replace("\\/", "/");
        let regex = Regex::new(&if flags.is_empty() { body } else { format!("(?{flags}){body}") }).ok()?;
        self.rest = &rest[len..];
        Some(Expr::Regex(regex, rest[..len].contains('g')))
    }
}
