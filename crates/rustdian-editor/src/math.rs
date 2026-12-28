//! Formulas, set by the rules of TeX with the fonts of MathJax (Fase 3 spec, §6.11).
//!
//! Lengths are in ems, from the baseline up. `typeset` knows nothing about the screen.
//!
//! shortcut: no chemistry, `\newenvironment` nor `\def` with signs between its arguments; add them when a note needs them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use crate::syntax::HighlightKind;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Glyph {
    /// Suffix of its font: `mjx-tex-n`.
    pub face: &'static str,
    pub ch: char,
    pub size: f32,
    pub x: f32,
    pub y: f32,
    pub color: Option<u32>,
    /// Of a `\tag`: `x` goes from the right end of the row.
    pub tag: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Formula {
    pub glyphs: Vec<Glyph>,
    /// Left, bottom, width, height and color.
    pub rules: Vec<([f32; 4], Option<u32>)>,
    pub width: f32,
    pub above: f32,
    pub below: f32,
    /// It cannot be read, so its source goes on a yellow background.
    pub bad: bool,
}

const AXIS: f32 = 0.25;
const RULE: f32 = 0.06;
const X_HEIGHT: f32 = 0.442;
const RED: u32 = 0xff0000;

#[derive(Debug, Clone, Copy)]
struct Metric {
    width: f32,
    above: f32,
    below: f32,
    left: f32,
    right: f32,
}

fn metric(face: &str, ch: char) -> Option<Metric> {
    static FACES: OnceLock<HashMap<&'static str, ttf_parser::Face<'static>>> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        let fonts = rustdian_theme::MATH_FONTS.iter();
        fonts.filter_map(|(name, bytes)| Some((*name, ttf_parser::Face::parse(bytes, 0).ok()?))).collect()
    });
    let face = faces.get(face)?;
    let glyph = face.glyph_index(ch)?;
    let em = |value: i16| f32::from(value) / f32::from(face.units_per_em());
    let width = f32::from(face.glyph_hor_advance(glyph)?) / f32::from(face.units_per_em());
    let bounds = face.glyph_bounding_box(glyph).unwrap_or(ttf_parser::Rect { x_min: 0, y_min: 0, x_max: 0, y_max: 0 });
    Some(Metric { width, above: em(bounds.y_max), below: -em(bounds.y_min), left: em(bounds.x_min), right: em(bounds.x_max) })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Inner,
}
use Class::*;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Letters {
    Math,
    Roman,
    Bold,
    BoldItalic,
    Double,
    Script,
    Calligraphic,
    Fraktur,
    Sans,
    Mono,
}

#[derive(Debug, Clone)]
enum Node {
    Row(Vec<Node>),
    Char(&'static str, char, Class),
    /// `sum` and the like, and whether what goes with it is over and under.
    Big(char, Option<bool>),
    Name(String, bool),
    Text(String),
    Unknown(String),
    Space(f32),
    Level(u8),
    Frac { up: Box<Node>, down: Box<Node>, line: bool, level: Option<u8>, fences: Option<(char, char)> },
    Root(Option<Box<Node>>, Box<Node>),
    Script(Box<Node>, Option<Box<Node>>, Option<Box<Node>>),
    Fence(char, Vec<Node>, char),
    Middle(char),
    Sized(char, u8, Class),
    Accent(char, Box<Node>, bool),
    /// A line, a brace or an arrow over or under something.
    Along(char, Box<Node>, bool),
    Stack(Box<Node>, Option<Box<Node>>, Option<Box<Node>>),
    Table { rows: Vec<Vec<Node>>, aligns: Vec<char>, row_gap: f32, column_gap: f32, level: u8 },
    Colored(u32, Box<Node>),
    As(Class, Box<Node>),
    Ghost(Box<Node>, bool, bool),
    Framed(Box<Node>),
    Tag(Box<Node>),
}

/// Names of signs, by class. Letters follow their name.
const ORDS: &str = "alpha 𝛼 beta 𝛽 gamma 𝛾 delta 𝛿 epsilon 𝜖 varepsilon 𝜀 zeta 𝜁 eta 𝜂 theta 𝜃 vartheta 𝜗 iota 𝜄 kappa 𝜅 varkappa 𝜘 lambda 𝜆 mu 𝜇 nu 𝜈 \
    xi 𝜉 omicron 𝜊 pi 𝜋 varpi 𝜛 rho 𝜌 varrho 𝜚 sigma 𝜎 varsigma 𝜍 tau 𝜏 upsilon 𝜐 phi 𝜙 varphi 𝜑 chi 𝜒 psi 𝜓 omega 𝜔 Gamma Γ Delta Δ Theta Θ \
    Lambda Λ Xi Ξ Pi Π Sigma Σ Upsilon Υ Phi Φ Psi Ψ Omega Ω infty ∞ partial 𝜕 nabla ∇ hbar ℏ ell ℓ Re ℜ Im ℑ aleph ℵ beth ℶ wp ℘ emptyset ∅ \
    varnothing ∅ forall ∀ exists ∃ nexists ∄ neg ¬ lnot ¬ top ⊤ bot ⊥ angle ∠ triangle △ square □ Box □ blacksquare ■ diamondsuit ♢ heartsuit ♡ \
    clubsuit ♣ spadesuit ♠ sharp ♯ flat ♭ natural ♮ prime ′ backslash \\ vert | | ‖ Vert ‖ % % $ $ # # & & _ _ degree ° dagger † S § P ¶ copyright © \
    imath 𝚤 jmath 𝚥 checkmark ✓ complement ∁ mho ℧ surd √ dots … ldots … cdots ⋯ vdots ⋮ ddots ⋱ dotsc … dotsb ⋯ dotsm ⋯ dotsi ⋯ pounds £ yen ¥";
const BINS: &str = "pm ± mp ∓ times × div ÷ cdot ⋅ ast ∗ star ⋆ circ ∘ bullet ∙ cap ∩ cup ∪ uplus ⊎ sqcap ⊓ sqcup ⊔ vee ∨ lor ∨ wedge ∧ land ∧ \
    setminus ∖ wr ≀ diamond ⋄ oplus ⊕ ominus ⊖ otimes ⊗ oslash ⊘ odot ⊙ amalg ⨿ ddagger ‡ ltimes ⋉ rtimes ⋊ dotplus ∔ triangleleft ◃ triangleright ▹";
const RELS: &str = "leq ≤ le ≤ geq ≥ ge ≥ neq ≠ ne ≠ equiv ≡ approx ≈ sim ∼ simeq ≃ cong ≅ propto ∝ ll ≪ gg ≫ prec ≺ succ ≻ preceq ⪯ succeq ⪰ \
    subset ⊂ supset ⊃ subseteq ⊆ supseteq ⊇ subsetneq ⊊ supsetneq ⊋ sqsubseteq ⊑ sqsupseteq ⊒ in ∈ ni ∋ notin ∉ mid ∣ nmid ∤ parallel ∥ perp ⟂ \
    vdash ⊢ dashv ⊣ models ⊨ vDash ⊨ asymp ≍ doteq ≐ leqslant ⩽ geqslant ⩾ triangleq ≜ colon : therefore ∴ because ∵ lesssim ≲ gtrsim ≳ \
    to → rightarrow → leftarrow ← gets ← leftrightarrow ↔ Rightarrow ⇒ Leftarrow ⇐ Leftrightarrow ⇔ implies ⟹ impliedby ⟸ iff ⟺ mapsto ↦ \
    longrightarrow ⟶ longleftarrow ⟵ longleftrightarrow ⟷ Longrightarrow ⟹ Longleftarrow ⟸ Longleftrightarrow ⟺ longmapsto ⟼ uparrow ↑ \
    downarrow ↓ updownarrow ↕ Uparrow ⇑ Downarrow ⇓ nearrow ↗ searrow ↘ swarrow ↙ nwarrow ↖ hookrightarrow ↪ hookleftarrow ↩ \
    rightharpoonup ⇀ rightharpoondown ⇁ leftharpoonup ↼ leftharpoondown ↽ rightleftharpoons ⇌ leadsto ⇝ rightleftarrows ⇄ bowtie ⋈ smile ⌣ frown ⌢";
const BIGS: &str = "sum ∑ prod ∏ coprod ∐ int ∫ iint ∬ iiint ∭ oint ∮ bigcup ⋃ bigcap ⋂ bigvee ⋁ bigwedge ⋀ bigoplus ⨁ bigotimes ⨂ bigodot ⨀ \
    biguplus ⨄ bigsqcup ⨆";
const FENCES: &str = "{ { } } lbrace { rbrace } langle ⟨ rangle ⟩ lfloor ⌊ rfloor ⌋ lceil ⌈ rceil ⌉ lvert | rvert | lVert ‖ rVert ‖ lbrack [ rbrack ]";
const NAMES: &str = " arccos arcsin arctan arg cos cosh cot coth csc deg dim exp hom ker lg ln log sec sin sinh tan tanh ";
const LIMITS: &str = " det gcd inf lim max min Pr sup limsup liminf injlim projlim ";
const ACCENTS: &str = "hat ˆ check ˇ tilde ˜ acute ´ grave ` dot ˙ ddot ¨ breve ˘ bar ¯ mathring ˚ vec ⃗ widehat ˆ widetilde ˜";
const COLORS: &str = "black 000000 white ffffff red ff0000 green 008000 blue 0000ff cyan 00ffff magenta ff00ff yellow ffff00 gray 808080 grey 808080 \
    orange ffa500 purple 800080 brown a52a2a pink ffc0cb lime 00ff00 teal 008080 violet ee82ee olive 808000 navy 000080 maroon 800000";

fn named<'a>(table: &'a str, name: &str) -> Option<&'a str> {
    let mut words = table.split_ascii_whitespace();
    while let (Some(known), Some(value)) = (words.next(), words.next()) {
        if known == name {
            return Some(value);
        }
    }
    None
}

fn sign(table: &str, name: &str) -> Option<char> {
    named(table, name)?.chars().next()
}

/// A color written as in the web, by name or with `#`.
pub(crate) fn color(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = named(COLORS, text).or(text.strip_prefix('#'))?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(value),
        3 => Some([value >> 8, value >> 4 & 15, value & 15].into_iter().fold(0, |sum, digit| sum << 8 | digit * 17)),
        _ => None,
    }
}

/// The font and the character that draw a letter or a digit.
fn letter(ch: char, letters: Letters) -> (&'static str, char) {
    let shift = |from: char, to: u32| char::from_u32(to + (ch as u32 - from as u32)).unwrap_or(ch);
    // Upper case, lower case and digits of each alphabet, and the letters Unicode had before.
    let (upper, lower, digits, known): (u32, u32, u32, &str) = match letters {
        Letters::Roman => return ("n", ch),
        Letters::Calligraphic if ch.is_ascii_uppercase() => return ("c", ch),
        Letters::Math | Letters::Calligraphic => (0x1D434, 0x1D44E, 0x30, "hℎ"),
        Letters::Bold => (0x1D400, 0x1D41A, 0x1D7CE, ""),
        Letters::BoldItalic => (0x1D468, 0x1D482, 0x1D7CE, ""),
        Letters::Double => (0x1D538, 0x1D552, 0x1D7D8, "CℂHℍNℕPℙQℚRℝZℤ"),
        Letters::Script => (0x1D49C, 0x1D4B6, 0x30, "BℬEℰFℱHℋIℐLℒMℳRℛeℯgℊoℴ"),
        Letters::Fraktur => (0x1D504, 0x1D51E, 0x30, "CℭHℌIℑRℜZℨ"),
        Letters::Sans => (0x1D5A0, 0x1D5BA, 0x1D7E2, ""),
        Letters::Mono => (0x1D670, 0x1D68A, 0x1D7F6, ""),
    };
    let mut pairs = known.chars();
    while let (Some(plain), Some(drawn)) = (pairs.next(), pairs.next()) {
        if plain == ch {
            return ("n", drawn);
        }
    }
    let drawn = match ch {
        'A'..='Z' => shift('A', upper),
        'a'..='z' => shift('a', lower),
        '0'..='9' => shift('0', digits),
        '𝛼'..='𝜛' if matches!(letters, Letters::Bold | Letters::BoldItalic) => shift('𝛼', 0x1D736),
        _ => ch,
    };
    match metric("n", drawn) {
        Some(_) => ("n", drawn),
        None => ("n", ch),
    }
}

struct Reader<'a> {
    rest: &'a str,
    letters: Letters,
    depth: usize,
}

/// What a formula that cannot be read gives; the original shows its source.
struct Bad;
type Read<T> = Result<T, Bad>;

impl Reader<'_> {
    fn peek(&mut self) -> Option<char> {
        loop {
            self.rest = self.rest.trim_start();
            match self.rest.strip_prefix('%') {
                Some(comment) => self.rest = comment.split_once('\n').map_or("", |(_, rest)| rest),
                None => return self.rest.chars().next(),
            }
        }
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.rest = &self.rest[ch.len_utf8()..];
        Some(ch)
    }

    fn eat(&mut self, text: &str) -> bool {
        self.peek();
        let found = self.rest.strip_prefix(text);
        self.rest = found.unwrap_or(self.rest);
        found.is_some()
    }

    /// The name after a `\`.
    fn name(&mut self) -> String {
        let len = self.rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(self.rest.len());
        let len = if len == 0 { self.rest.chars().next().map_or(0, char::len_utf8) } else { len };
        let (name, rest) = self.rest.split_at(len);
        self.rest = rest;
        name.to_owned()
    }

    /// The text of `{...}`, as written.
    fn raw(&mut self) -> Read<String> {
        if !self.eat("{") {
            return self.next().map(String::from).ok_or(Bad);
        }
        let mut depth = 0;
        for (at, ch) in self.rest.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    let text = self.rest[..at].to_owned();
                    self.rest = &self.rest[at + 1..];
                    return Ok(text);
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        Err(Bad)
    }

    fn option(&mut self) -> Read<Option<String>> {
        if !self.eat("[") {
            return Ok(None);
        }
        let (text, rest) = self.rest.split_once(']').ok_or(Bad)?;
        let text = text.to_owned();
        self.rest = rest;
        Ok(Some(text))
    }

    fn argument(&mut self) -> Read<Box<Node>> {
        match self.peek() {
            None | Some('}' | '&' | '^' | '_') => Err(Bad),
            _ => Ok(Box::new(self.atom()?)),
        }
    }

    fn with(&mut self, letters: Letters) -> Read<Node> {
        let before = std::mem::replace(&mut self.letters, letters);
        let node = self.argument();
        self.letters = before;
        node.map(|node| *node)
    }

    /// A list up to `}`, `&`, `\\`, `\right`, `\end`, or the end.
    fn list(&mut self) -> Read<Vec<Node>> {
        // Deep nesting would use up the stack.
        if self.depth > 60 {
            return Err(Bad);
        }
        self.depth += 1;
        let letters = self.letters;
        let mut out: Vec<Node> = Vec::new();
        while let Some(ch) = self.peek() {
            let ends = |name: &str| self.rest.strip_prefix(name).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()));
            if matches!(ch, '}' | '&') || ["\\\\", "\\cr"].iter().any(|end| self.rest.starts_with(end)) || ends("\\right") || ends("\\end") {
                break;
            }
            if ends("\\over") || ends("\\choose") {
                let line = self.rest.starts_with("\\over");
                self.rest = &self.rest[if line { 5 } else { 7 }..];
                let (up, down) = (Box::new(Node::Row(std::mem::take(&mut out))), Box::new(Node::Row(self.list()?)));
                out.push(Node::Frac { up, down, line, level: None, fences: (!line).then_some(('(', ')')) });
                break;
            }
            let base = if matches!(ch, '^' | '_' | '\'') { Node::Row(Vec::new()) } else { self.atom()? };
            out.push(self.scripts(base)?);
        }
        self.letters = letters;
        self.depth -= 1;
        Ok(out)
    }

    fn scripts(&mut self, mut base: Node) -> Read<Node> {
        let (mut down, mut up) = (None, None);
        loop {
            match self.peek() {
                Some('\'') => {
                    let mut primes = Vec::new();
                    while self.eat("'") {
                        primes.push(Node::Char("n", '′', Ord));
                    }
                    if self.eat("^") {
                        primes.push(*self.argument()?);
                    }
                    if up.replace(Box::new(Node::Row(primes))).is_some() {
                        return Err(Bad);
                    }
                }
                Some(ch @ ('^' | '_')) => {
                    self.next();
                    let argument = self.argument()?;
                    if (if ch == '^' { &mut up } else { &mut down }).replace(argument).is_some() {
                        return Err(Bad);
                    }
                }
                _ if self.eat("\\limits") => {
                    if let Node::Big(_, limits) = &mut base {
                        *limits = Some(true);
                    }
                }
                _ if self.eat("\\nolimits") => {
                    if let Node::Big(_, limits) = &mut base {
                        *limits = Some(false);
                    }
                }
                _ => break,
            }
        }
        Ok(if up.is_some() || down.is_some() { Node::Script(Box::new(base), down, up) } else { base })
    }

    fn fence(&mut self) -> Read<char> {
        let ch = self.next().ok_or(Bad)?;
        Ok(match ch {
            '\\' => {
                let name = self.name();
                let arrow = || sign(RELS, &name).filter(|ch| "↑↓↕⇑⇓".contains(*ch));
                sign(FENCES, &name).or_else(|| sign(ORDS, &name).filter(|ch| "|‖\\".contains(*ch))).or_else(arrow).ok_or(Bad)?
            }
            '<' => '⟨',
            '>' => '⟩',
            '(' | ')' | '[' | ']' | '|' | '/' | '.' => ch,
            _ => return Err(Bad),
        })
    }

    fn atom(&mut self) -> Read<Node> {
        let ch = self.next().ok_or(Bad)?;
        let plain = |ch: char, class: Class| Ok(Node::Char("n", ch, class));
        match ch {
            '{' => {
                let list = self.list()?;
                self.eat("}").then_some(Node::Row(list)).ok_or(Bad)
            }
            '}' | '&' | '^' | '_' | '#' | '$' => Err(Bad),
            '\\' => self.command(),
            '~' => Ok(Node::Space(0.25)),
            '-' => plain('−', Bin),
            '*' => plain('∗', Bin),
            '+' => plain('+', Bin),
            '=' | '<' | '>' | ':' => plain(ch, Rel),
            '(' | '[' => plain(ch, Open),
            ')' | ']' | '!' | '?' => plain(ch, Close),
            ',' | ';' => plain(ch, Punct),
            _ if ch.is_ascii_alphanumeric() => {
                let (face, ch) = letter(ch, self.letters);
                Ok(Node::Char(face, ch, Ord))
            }
            _ if metric("n", ch).is_some() => {
                let class = |table: &str| table.split_ascii_whitespace().skip(1).step_by(2).any(|known| known.starts_with(ch));
                plain(ch, if class(RELS) { Rel } else if class(BINS) { Bin } else { Ord })
            }
            _ => Ok(Node::Text(ch.to_string())),
        }
    }

    fn frac(&mut self, line: bool, level: Option<u8>) -> Read<Node> {
        let (up, down) = (self.argument()?, self.argument()?);
        Ok(Node::Frac { up, down, line, level, fences: (!line).then_some(('(', ')')) })
    }

    fn command(&mut self) -> Read<Node> {
        let name = self.name();
        let known = |table, class| sign(table, &name).map(|ch| (ch, class));
        if let Some((ch, class)) = known(ORDS, Ord).or(known(BINS, Bin)).or(known(RELS, Rel)) {
            let class = if name.ends_with("dots") { Inner } else { class };
            let class = if name == "colon" { Punct } else { class };
            let (face, ch) = letter(ch, self.letters);
            return Ok(Node::Char(face, ch, class));
        }
        if let Some(ch) = sign(BIGS, &name) {
            return Ok(Node::Big(ch, None));
        }
        if let Some(ch) = sign(FENCES, &name) {
            return Ok(Node::Char("n", ch, if "{⟨⌊⌈[".contains(ch) || name.starts_with("lv") || name.starts_with("lV") { Open } else { Close }));
        }
        if let Some(ch) = sign(ACCENTS, &name) {
            return Ok(Node::Accent(ch, self.argument()?, name.starts_with("wide")));
        }
        for (table, limits) in [(NAMES, false), (LIMITS, true)] {
            if table.contains(&format!(" {name} ")) {
                let shown = if name.len() > 5 && name.starts_with("lim") { name.replacen("lim", "lim ", 1) } else { name };
                return Ok(Node::Name(shown, limits));
            }
        }
        let class = |class, node: Read<Box<Node>>| Ok(Node::As(class, node?));
        match name.as_str() {
            "" => Err(Bad),
            "," | "thinspace" => Ok(Node::Space(1. / 6.)),
            ":" | ">" | "medspace" => Ok(Node::Space(2. / 9.)),
            ";" | "thickspace" => Ok(Node::Space(5. / 18.)),
            "!" => Ok(Node::Space(-1. / 6.)),
            " " | "\n" | "nobreakspace" => Ok(Node::Space(0.25)),
            "enspace" => Ok(Node::Space(0.5)),
            "quad" => Ok(Node::Space(1.)),
            "qquad" => Ok(Node::Space(2.)),
            "hspace" | "mspace" | "hskip" | "kern" => {
                let text = self.raw()?;
                let digits = text.find(|c: char| !matches!(c, '0'..='9' | '.' | '-')).unwrap_or(text.len());
                let value: f32 = text[..digits].parse().map_err(|_| Bad)?;
                let unit = match text[digits..].trim() {
                    "em" => 1.,
                    "ex" => X_HEIGHT,
                    "mu" => 1. / 18.,
                    "pt" => 0.1,
                    "px" => 1. / 16.,
                    "cm" => 2.845,
                    _ => return Err(Bad),
                };
                Ok(Node::Space(value * unit))
            }
            "frac" => self.frac(true, None),
            "dfrac" | "cfrac" => self.frac(true, Some(0)),
            "tfrac" => self.frac(true, Some(1)),
            "binom" => self.frac(false, None),
            "dbinom" => self.frac(false, Some(0)),
            "tbinom" => self.frac(false, Some(1)),
            "sqrt" => {
                let index = match self.option()? {
                    Some(text) => Some(Box::new(Node::Row(parse(&text, self.depth)?))),
                    None => None,
                };
                Ok(Node::Root(index, self.argument()?))
            }
            "text" | "textrm" | "textnormal" | "mbox" | "hbox" | "textup" | "textit" | "textbf" | "texttt" | "textsf" => {
                let text = self.raw()?;
                let letters = match name.as_str() {
                    "textbf" => Letters::Bold,
                    "texttt" => Letters::Mono,
                    "textsf" => Letters::Sans,
                    "textit" => Letters::Math,
                    _ => Letters::Roman,
                };
                let mut parts = Vec::new();
                for (at, part) in text.split('$').enumerate() {
                    if at % 2 == 1 {
                        parts.push(Node::Row(parse(part, self.depth)?));
                    } else {
                        parts.push(Node::Text(part.chars().map(|ch| if ch.is_ascii_alphanumeric() { letter(ch, letters).1 } else { ch }).collect()));
                    }
                }
                Ok(Node::Row(parts))
            }
            "operatorname" => {
                let limits = self.eat("*");
                Ok(Node::Name(self.raw()?.replace("\\,", " "), limits))
            }
            "mathrm" | "rm" => self.styled(&name, Letters::Roman),
            "mathbf" | "bf" => self.styled(&name, Letters::Bold),
            "boldsymbol" | "bm" => self.styled(&name, Letters::BoldItalic),
            "mathit" | "it" | "mathnormal" => self.styled(&name, Letters::Math),
            "mathbb" | "Bbb" => self.styled(&name, Letters::Double),
            "mathcal" | "cal" => self.styled(&name, Letters::Calligraphic),
            "mathscr" => self.styled(&name, Letters::Script),
            "mathfrak" => self.styled(&name, Letters::Fraktur),
            "mathsf" | "sf" => self.styled(&name, Letters::Sans),
            "mathtt" | "tt" => self.styled(&name, Letters::Mono),
            "displaystyle" => Ok(Node::Level(0)),
            "textstyle" => Ok(Node::Level(1)),
            "scriptstyle" => Ok(Node::Level(2)),
            "scriptscriptstyle" => Ok(Node::Level(3)),
            "left" => {
                let open = self.fence()?;
                let body = self.list()?;
                if !self.eat("\\right") {
                    return Err(Bad);
                }
                Ok(Node::Fence(open, body, self.fence()?))
            }
            "middle" => Ok(Node::Middle(self.fence()?)),
            "big" | "bigl" | "bigr" | "bigm" | "Big" | "Bigl" | "Bigr" | "Bigm" | "bigg" | "biggl" | "biggr" | "biggm" | "Bigg" | "Biggl" | "Biggr" | "Biggm" => {
                let size = u8::from(name.starts_with('B')) + if name[1..].starts_with("igg") { 3 } else { 1 };
                let class = if name.ends_with('l') { Open } else if name.ends_with('r') { Close } else if name.ends_with('m') { Rel } else { Ord };
                Ok(Node::Sized(self.fence()?, size, class))
            }
            "overline" => Ok(Node::Along('─', self.argument()?, true)),
            "underline" => Ok(Node::Along('─', self.argument()?, false)),
            "overbrace" => Ok(Node::Along('}', self.argument()?, true)),
            "underbrace" => Ok(Node::Along('}', self.argument()?, false)),
            "overrightarrow" => Ok(Node::Along('→', self.argument()?, true)),
            "overleftarrow" => Ok(Node::Along('←', self.argument()?, true)),
            "overset" | "stackrel" => {
                let over = self.argument()?;
                Ok(Node::Stack(self.argument()?, None, Some(over)))
            }
            "underset" => {
                let under = self.argument()?;
                Ok(Node::Stack(self.argument()?, Some(under), None))
            }
            "xrightarrow" | "xleftarrow" => {
                let under = self.option()?.map(|text| parse(&text, self.depth).map(|list| Box::new(Node::Row(list)))).transpose()?;
                let arrow = Node::Along(if name == "xrightarrow" { '⟶' } else { '⟵' }, self.argument()?, true);
                Ok(Node::As(Rel, Box::new(match under {
                    Some(under) => Node::Stack(Box::new(arrow), Some(under), None),
                    None => arrow,
                })))
            }
            "substack" => {
                let text = self.raw()?;
                let mut inside = Reader { rest: &text, letters: self.letters, depth: self.depth };
                let rows = inside.rows()?;
                Ok(Node::Table { rows, aligns: Vec::new(), row_gap: 0.1, column_gap: 0., level: 2 })
            }
            "mathop" => class(Op, self.argument()),
            "mathbin" => class(Bin, self.argument()),
            "mathrel" => class(Rel, self.argument()),
            "mathord" => class(Ord, self.argument()),
            "mathopen" => class(Open, self.argument()),
            "mathclose" => class(Close, self.argument()),
            "mathpunct" => class(Punct, self.argument()),
            "mathinner" => class(Inner, self.argument()),
            "phantom" => Ok(Node::Ghost(self.argument()?, true, true)),
            "hphantom" => Ok(Node::Ghost(self.argument()?, true, false)),
            "vphantom" => Ok(Node::Ghost(self.argument()?, false, true)),
            "boxed" | "fbox" => Ok(Node::Framed(self.argument()?)),
            "not" => {
                let next = self.argument()?;
                Ok(match *next {
                    Node::Char(_, '=', _) => Node::Char("n", '≠', Rel),
                    Node::Char(_, '∈', _) => Node::Char("n", '∉', Rel),
                    Node::Char(_, '∃', _) => Node::Char("n", '∄', Ord),
                    Node::Char(_, '≡', _) => Node::Char("n", '≢', Rel),
                    Node::Char(_, '⊂', _) => Node::Char("n", '⊄', Rel),
                    Node::Char(_, '⊆', _) => Node::Char("n", '⊈', Rel),
                    other => other,
                })
            }
            "pmod" | "bmod" | "mod" => {
                let word = Node::Name("mod".into(), false);
                if name == "bmod" {
                    return Ok(Node::As(Bin, Box::new(word)));
                }
                let inside = *self.argument()?;
                let list = vec![Node::Char("n", '(', Open), word, Node::Space(1. / 3.), inside, Node::Char("n", ')', Close)];
                Ok(Node::Row([vec![Node::Space(1.)], if name == "mod" { list[1..4].to_vec() } else { list }].concat()))
            }
            "color" | "textcolor" => {
                let color = self.raw()?;
                let color = self::color(&color).ok_or(Bad)?;
                let inside = if name == "color" { Box::new(Node::Row(self.list()?)) } else { self.argument()? };
                Ok(Node::Colored(color, inside))
            }
            "tag" => {
                let bare = self.eat("*");
                let text = Node::Text(self.raw()?);
                let sign = |ch, class| Node::Char("n", ch, class);
                Ok(Node::Tag(Box::new(if bare { text } else { Node::Row(vec![sign('(', Open), text, sign(')', Close)]) })))
            }
            "label" | "nonumber" | "notag" | "limits" | "nolimits" => {
                if name == "label" {
                    self.raw()?;
                }
                Ok(Node::Space(0.))
            }
            "begin" => self.environment(),
            _ => Ok(Node::Unknown(format!("\\{name}"))),
        }
    }

    /// `\mathbf{x}`, or `\bf`, which goes on to the end of its group.
    fn styled(&mut self, name: &str, letters: Letters) -> Read<Node> {
        if name.starts_with("math") || matches!(name, "Bbb" | "boldsymbol" | "bm") {
            return self.with(letters);
        }
        self.letters = letters;
        Ok(Node::Space(0.))
    }

    fn rows(&mut self) -> Read<Vec<Vec<Node>>> {
        let mut rows = vec![Vec::new()];
        loop {
            let cell = Node::Row(self.list()?);
            if let Some(row) = rows.last_mut() {
                row.push(cell);
            }
            if self.eat("&") {
                continue;
            }
            if !self.eat("\\\\") && !self.eat("\\cr") {
                break;
            }
            self.option()?;
            while self.eat("\\hline") {}
            rows.push(Vec::new());
        }
        // A `\\` at the end does not open a row.
        if rows.len() > 1 && rows.last().is_some_and(|row| matches!(row.as_slice(), [Node::Row(cell)] if cell.is_empty())) {
            rows.pop();
        }
        Ok(rows)
    }

    fn environment(&mut self) -> Read<Node> {
        let name = self.raw()?;
        let kind = name.trim_end_matches('*');
        let spec = if matches!(kind, "array" | "alignedat" | "alignat") { self.raw()? } else { String::new() };
        while self.eat("\\hline") {}
        let rows = self.rows()?;
        if !self.eat("\\end") || self.raw()? != name {
            return Err(Bad);
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let table = |aligns: Vec<char>, row_gap, column_gap, level| Node::Table { rows, aligns, row_gap, column_gap, level };
        let fences = |open, close, table| Node::Fence(open, vec![table], close);
        Ok(match kind {
            "matrix" => table(Vec::new(), 0.4, 1., 1),
            "pmatrix" => fences('(', ')', table(Vec::new(), 0.4, 1., 1)),
            "bmatrix" => fences('[', ']', table(Vec::new(), 0.4, 1., 1)),
            "Bmatrix" => fences('{', '}', table(Vec::new(), 0.4, 1., 1)),
            "vmatrix" => fences('|', '|', table(Vec::new(), 0.4, 1., 1)),
            "Vmatrix" => fences('‖', '‖', table(Vec::new(), 0.4, 1., 1)),
            "smallmatrix" => table(Vec::new(), 0.2, 0.333, 2),
            "array" => table(spec.chars().filter(|c| "lcr".contains(*c)).collect(), 0.4, 1., 1),
            "cases" => fences('{', '.', table(vec!['l'; columns], 0.2, 1., 1)),
            "rcases" => fences('.', '}', table(vec!['l'; columns], 0.2, 1., 1)),
            "aligned" | "align" | "alignedat" | "alignat" | "split" | "eqnarray" => {
                table((0..columns).map(|at| if at % 2 == 0 { 'r' } else { 'l' }).collect(), 0.3, -1., 0)
            }
            "gathered" | "gather" | "equation" | "multline" => table(Vec::new(), 0.3, 0., 0),
            _ => return Err(Bad),
        })
    }
}

fn parse(text: &str, depth: usize) -> Read<Vec<Node>> {
    let mut reader = Reader { rest: text, letters: Letters::Math, depth: depth + 1 };
    let rows = reader.rows()?;
    if reader.peek().is_some() || rows.iter().any(|row| row.len() > 1) {
        return Err(Bad);
    }
    let mut lines: Vec<Node> = rows.into_iter().flatten().collect();
    match lines.pop() {
        Some(Node::Row(list)) if lines.is_empty() => Ok(list),
        Some(last) => {
            let rows = lines.into_iter().chain([last]).map(|line| vec![line]).collect();
            Ok(vec![Node::Table { rows, aligns: Vec::new(), row_gap: 0.3, column_gap: 0., level: 0 }])
        }
        None => Ok(Vec::new()),
    }
}

/// Something already set, with its left end at zero.
#[derive(Debug, Clone, Default)]
struct Set {
    formula: Formula,
    /// How far the last letter leans past its width, which counts it.
    lean: f32,
    /// A single letter, whose scripts have a fixed place.
    single: bool,
}

impl Set {
    fn put(&mut self, other: Set, x: f32, y: f32) {
        let (mine, other) = (&mut self.formula, other.formula);
        let empty = mine.glyphs.is_empty() && mine.rules.is_empty() && mine.width == 0. && mine.above == 0. && mine.below == 0.;
        mine.above = if empty { other.above + y } else { mine.above.max(other.above + y) };
        mine.below = if empty { other.below - y } else { mine.below.max(other.below - y) };
        mine.width = mine.width.max(x + other.width);
        mine.glyphs.extend(other.glyphs.into_iter().map(|glyph| Glyph { x: glyph.x + if glyph.tag { 0. } else { x }, y: glyph.y + y, ..glyph }));
        mine.rules.extend(other.rules.into_iter().map(|([left, bottom, width, height], color)| ([left + x, bottom + y, width, height], color)));
    }

    fn rule(&mut self, left: f32, bottom: f32, width: f32, height: f32) {
        let formula = Formula { rules: vec![([0., 0., width, height], None)], width, above: height, ..Formula::default() };
        self.put(Set { formula, ..Set::default() }, left, bottom);
    }

    fn height(&self) -> f32 {
        self.formula.above + self.formula.below
    }

    fn center(&self) -> f32 {
        (self.formula.above - self.formula.below) / 2.
    }
}

#[derive(Clone, Copy)]
struct Style {
    /// 0 for a formula on its own, 1 inside the text, 2 and 3 for scripts.
    level: u8,
    cramped: bool,
}

impl Style {
    fn size(self) -> f32 {
        [1., 1., 0.707, 0.5][usize::from(self.level.min(3))]
    }

    fn script(self, cramped: bool) -> Self {
        Self { level: if self.level < 2 { 2 } else { 3 }, cramped: self.cramped || cramped }
    }

    fn part(self, cramped: bool) -> Self {
        Self { level: (self.level + 1).min(3), cramped: self.cramped || cramped }
    }
}

fn glyph(face: &'static str, ch: char, size: f32) -> Set {
    let known = metric(face, ch).map(|metric| (face, metric)).or_else(|| Some(("n", metric("n", ch)?)));
    let Some((face, metric)) = known else { return Set::default() };
    let lean = (metric.right - metric.width).max(0.) * size;
    let formula = Formula {
        glyphs: vec![Glyph { face, ch, size, x: 0., y: 0., color: None, tag: false }],
        rules: Vec::new(),
        width: metric.width * size + lean,
        above: metric.above * size,
        below: metric.below * size,
        bad: false,
    };
    Set { formula, lean, single: true }
}

fn text(text: &str, size: f32) -> Set {
    let mut out = Set::default();
    for ch in text.chars() {
        let x = out.formula.width;
        if ch.is_whitespace() {
            out.formula.width += 0.25 * size;
            continue;
        }
        // The fonts bring letters and accents apart.
        const ACCENTED: &str = "áa´ée´íı´óo´úu´ñn˜üu¨àa`èe`ìı`òo`ùu`âaˆêeˆîıˆôoˆûuˆäa¨ëe¨ïı¨öo¨ãa˜õo˜ÁA´ÉE´ÍI´ÓO´ÚU´ÑN˜ÜU¨";
        let signs: Vec<char> = ACCENTED.chars().collect();
        match signs.chunks(3).find(|known| known[0] == ch) {
            Some(known) => {
                let (base, accent) = (glyph("n", known[1], size), glyph("n", known[2], size));
                let left = (base.formula.width - accent.formula.width) / 2.;
                let up = (base.formula.above - 0.442 * size).max(0.);
                out.put(base, x, 0.);
                out.put(accent, x + left, up);
            }
            None if metric("n", ch).is_some() => {
                let mut set = glyph("n", ch, size);
                // Letters of a word do not make room for their lean.
                set.formula.width -= set.lean;
                out.put(set, x, 0.);
            }
            None => out.put(glyph("n", '□', size), x, 0.),
        }
    }
    out
}

fn painted(mut set: Set, color: u32) -> Set {
    set.formula.glyphs.iter_mut().for_each(|glyph| glyph.color = glyph.color.or(Some(color)));
    set.formula.rules.iter_mut().for_each(|(_, own)| *own = own.or(Some(color)));
    set
}

/// A fence at least `need` tall, centered in the axis.
fn fence(ch: char, need: f32, size: f32) -> Set {
    let mut out = Set::default();
    if ch == '.' {
        out.formula.width = 0.12 * size;
        return out;
    }
    let sizes = ["n", "so", "lo", "s3", "s4"];
    let drawn = sizes.iter().filter(|face| metric(face, ch).is_some()).map(|face| glyph(face, ch, size));
    let set = match drawn.clone().find(|set| set.height() >= need) {
        Some(set) => set,
        None => match pieces(ch) {
            Some(parts) => tall(parts, need, size),
            None if "|‖".contains(ch) => tall([ch; 4], need, size),
            None => drawn.last().unwrap_or_default(),
        },
    };
    let y = AXIS * size - set.center();
    out.put(set, 0., y);
    out
}

/// Top, middle, bottom and what repeats between them.
fn pieces(ch: char) -> Option<[char; 4]> {
    Some(match ch {
        '(' => ['⎛', '⎜', '⎝', '⎜'],
        ')' => ['⎞', '⎟', '⎠', '⎟'],
        '[' => ['⎡', '⎢', '⎣', '⎢'],
        ']' => ['⎤', '⎥', '⎦', '⎥'],
        '{' => ['⎧', '⎨', '⎩', '⎪'],
        '}' => ['⎫', '⎬', '⎭', '⎪'],
        '⌊' => ['⎢', '⎢', '⎣', '⎢'],
        '⌋' => ['⎥', '⎥', '⎦', '⎥'],
        '⌈' => ['⎡', '⎢', '⎢', '⎢'],
        '⌉' => ['⎤', '⎥', '⎥', '⎥'],
        '√' => ['\u{e001}', '\u{e000}', '⎷', '\u{e000}'],
        _ => return None,
    })
}

fn tall([top, middle, bottom, more]: [char; 4], need: f32, size: f32) -> Set {
    let piece = |ch| glyph("s4", ch, size);
    let (top, middle, bottom, more) = (piece(top), piece(middle), piece(bottom), piece(more));
    let need = need.max(top.height() + middle.height() + bottom.height());
    let mut out = Set::default();
    let mut at = |set: &Set, from: f32| {
        let y = from + set.formula.below;
        out.put(set.clone(), 0., y);
    };
    let step = (more.height() * 0.9).max(0.05);
    let mut y = 0.;
    while y + more.height() < need {
        at(&more, y);
        y += step;
    }
    at(&more, need - more.height());
    at(&bottom, 0.);
    at(&middle, (need - middle.height()) / 2.);
    at(&top, need - top.height());
    out
}

/// The space between two classes, in eighteenths of an em; negative when scripts go without it.
fn space(left: Class, right: Class) -> f32 {
    match (left, right) {
        (Ord | Op | Close | Inner, Op) | (Op, Ord) => 3.,
        (Ord | Close | Inner, Bin) | (Bin, Ord | Op | Open | Inner) => -4.,
        (Rel, Rel) => 0.,
        (Ord | Op | Close | Inner, Rel) | (Rel, Ord | Op | Open | Inner) => -5.,
        (Ord | Op | Close, Inner) | (Inner, Ord | Open | Punct | Inner) | (Punct, _) => -3.,
        _ => 0.,
    }
}

fn class_of(node: &Node) -> Class {
    match node {
        Node::Char(_, _, class) | Node::Sized(_, _, class) | Node::As(class, _) => *class,
        Node::Big(..) | Node::Name(..) => Op,
        Node::Script(base, ..) | Node::Stack(base, ..) | Node::Accent(_, base, _) => class_of(base),
        Node::Along('}', ..) => Op,
        Node::Colored(_, inside) => class_of(inside),
        Node::Row(list) if list.len() == 1 => class_of(&list[0]),
        Node::Fence(..) => Inner,
        Node::Frac { line: true, .. } => Inner,
        Node::Middle(_) => Rel,
        _ => Ord,
    }
}

fn row(list: &[Node], mut style: Style, fences: f32) -> Set {
    let mut classes: Vec<Option<Class>> = list
        .iter()
        .map(|node| match node {
            Node::Space(_) | Node::Level(_) | Node::Tag(_) => None,
            // In the original a fraction is spaced like a letter.
            Node::Frac { .. } => Some(Ord),
            node => Some(class_of(node)),
        })
        .collect();
    let mut last: Option<usize> = None;
    for at in 0..classes.len() {
        let Some(class) = classes[at] else { continue };
        let before = last.and_then(|last| classes[last]);
        if class == Bin && matches!(before, None | Some(Op | Bin | Rel | Open | Punct)) {
            classes[at] = Some(Ord);
        } else if matches!(class, Rel | Close | Punct) && before == Some(Bin) {
            classes[last.unwrap_or(0)] = Some(Ord);
        }
        last = Some(at);
    }
    if let Some(last) = last.filter(|last| classes[*last] == Some(Bin)) {
        classes[last] = Some(Ord);
    }

    let mut out = Set::default();
    let mut before = None;
    for (node, class) in list.iter().zip(classes) {
        match node {
            Node::Level(level) => style.level = *level,
            Node::Space(width) => out.formula.width += width * style.size(),
            Node::Tag(_) => out.put(set(node, style), 0., 0.),
            node => {
                let Some(class) = class else { continue };
                let gap = before.map_or(0., |before| space(before, class));
                let gap = if gap < 0. && style.level > 1 { 0. } else { gap.abs() / 18. };
                before = Some(class);
                let set = match node {
                    Node::Middle(ch) => fence(*ch, fences, style.size()),
                    node => set(node, style),
                };
                let x = out.formula.width + gap * style.size();
                let (lean, single) = (set.lean, set.single && list.len() == 1);
                out.put(set, x, 0.);
                (out.lean, out.single) = (lean, single);
            }
        }
    }
    out
}

/// Puts `under` and `over` around `base`, all centered.
fn stack(base: Set, under: Option<Set>, over: Option<Set>, size: f32) -> Set {
    let widths = [Some(&base), under.as_ref(), over.as_ref()].map(|set| set.map_or(0., |set| set.formula.width));
    let width = widths.into_iter().fold(0., f32::max);
    let (above, below) = (base.formula.above, base.formula.below);
    let mut out = Set::default();
    out.put(base, (width - widths[0]) / 2., 0.);
    if let Some(over) = over {
        let y = above + (0.2 * size - over.formula.below).max(0.111 * size) + over.formula.below;
        out.put(over, (width - widths[2]) / 2., y);
        out.formula.above += 0.1 * size;
    }
    if let Some(under) = under {
        let y = below + (0.6 * size - under.formula.above).max(0.167 * size) + under.formula.above;
        out.put(under, (width - widths[1]) / 2., -y);
        out.formula.below += 0.1 * size;
    }
    out
}

fn scripts(base: &Node, down: Option<&Node>, up: Option<&Node>, style: Style) -> Set {
    let size = style.size();
    let small = style.script(false).size();
    let limits = match base {
        Node::Big(ch, limits) => limits.unwrap_or(style.level == 0 && !"∫∬∭∮".contains(*ch)),
        Node::Name(_, limits) => *limits && style.level == 0,
        Node::Along('}', ..) => true,
        Node::As(Op, _) => style.level == 0,
        _ => false,
    };
    let down = down.map(|node| set(node, style.script(true)));
    let up = up.map(|node| set(node, style.script(false)));
    let base = set(base, style);
    if limits {
        return stack(base, down, up, size);
    }
    let (lean, above, below) = (base.lean, base.formula.above, base.formula.below);
    let plain = base.formula.width - lean + 0.033 * size;
    let single = base.single;
    let mut out = Set::default();
    out.put(base, 0., 0.);
    let lowest = match () {
        _ if style.cramped => 0.289,
        _ if style.level == 0 => 0.413,
        _ => 0.363,
    };
    let mut rise = up.as_ref().map_or(0., |up| {
        let drop = if single { 0. } else { above - 0.386 * small };
        drop.max(lowest * size).max(up.formula.below + X_HEIGHT * size / 4.)
    });
    let mut fall = down.as_ref().map_or(0., |down| {
        let drop = if single { 0. } else { below + 0.05 * small };
        let least = if up.is_some() { 0.247 } else { 0.15 } * size;
        drop.max(least).max(if up.is_some() { 0. } else { down.formula.above - 0.8 * X_HEIGHT * size })
    });
    if let (Some(up), Some(down)) = (&up, &down) {
        let gap = (rise - up.formula.below) - (down.formula.above - fall);
        if gap < 4. * RULE * size {
            fall += 4. * RULE * size - gap;
            let more = 0.8 * X_HEIGHT * size - (rise - up.formula.below);
            if more > 0. {
                rise += more;
                fall -= more;
            }
        }
    }
    let shift = if lean > 0. { 1.05 * lean + 0.05 * size } else { 0. };
    if let Some(up) = up {
        out.put(up, plain + shift, rise);
    }
    if let Some(down) = down {
        out.put(down, plain, -fall);
    }
    out.formula.width += 0.05 * size;
    out
}

/// How much an accent moves to follow the lean of the letter under it.
fn skew(ch: char) -> f32 {
    const UPPER: &str = "56636366714633336333613333";
    let index = ch as u32;
    match index {
        0x1D434..=0x1D44D => UPPER.as_bytes().get((index - 0x1D434) as usize).map_or(0., |digit| f32::from(digit - b'0') * 0.028),
        // d f q p l t w j
        0x1D451 | 0x1D453 => 0.167,
        0x1D45D | 0x1D45E | 0x1D459 | 0x1D461 | 0x1D464 | 0x1D457 => 0.083,
        0x1D44E | 0x1D44F | 0x1D456 | 0x1D45A | 0x1D45B | 0x210E => 0.,
        0x1D44E..=0x1D467 => 0.045,
        _ => 0.,
    }
}

fn set(node: &Node, style: Style) -> Set {
    let size = style.size();
    match node {
        Node::Row(list) => row(list, style, 0.),
        Node::Char(face, ch, _) => glyph(face, *ch, size),
        Node::Big(ch, _) => Set { single: false, ..glyph(if style.level == 0 { "lo" } else { "so" }, *ch, size) },
        Node::Name(name, _) | Node::Text(name) => text(name, size),
        Node::Unknown(name) => painted(text(name, size), RED),
        Node::Tag(inside) => {
            let mut out = set(inside, style);
            let width = std::mem::take(&mut out.formula.width);
            // shortcut: a line inside a tag, like that of a fraction, is lost.
            out.formula.rules.clear();
            out.formula.glyphs.iter_mut().for_each(|glyph| (glyph.x, glyph.tag) = (glyph.x - width, true));
            out
        }
        Node::Space(width) => Set { formula: Formula { width: width * size, ..Formula::default() }, ..Set::default() },
        Node::Level(_) => Set::default(),
        Node::Middle(ch) | Node::Sized(ch, 0, _) => fence(*ch, 0., size),
        Node::Sized(ch, step, _) => fence(*ch, [1., 1.15, 1.75, 2.35, 2.95][usize::from(*step)] * size, size),
        Node::Colored(color, inside) => painted(set(inside, style), *color),
        Node::As(_, inside) => set(inside, style),
        Node::Frac { up, down, line, level, fences } => {
            let style = Style { level: level.unwrap_or(style.level), ..style };
            let display = style.level == 0;
            let (up, down) = (set(up, style.part(false)), set(down, style.part(true)));
            let pad = if *line { 0.1 * size } else { 0. };
            let inner = up.formula.width.max(down.formula.width) + pad * 2.;
            let (mut rise, mut fall) = if display { (0.676 * size, 0.686 * size) } else { (0.406 * size, 0.334 * size) };
            let axis = AXIS * size;
            if *line {
                let clear = if display { 3. } else { 1. } * RULE * size + RULE * size / 2.;
                rise = rise.max(axis + clear + up.formula.below);
                fall = fall.max(down.formula.above + clear - axis);
            } else {
                let clear = if display { 7. } else { 3. } * RULE * size;
                let gap = (rise - up.formula.below) - (down.formula.above - fall);
                if gap < clear {
                    rise += (clear - gap) / 2.;
                    fall += (clear - gap) / 2.;
                }
            }
            let mut body = Set::default();
            let (left_up, left_down) = ((inner - up.formula.width) / 2., (inner - down.formula.width) / 2.);
            body.put(up, left_up, rise);
            body.put(down, left_down, -fall);
            if *line {
                body.rule(0., axis - RULE * size / 2., inner, RULE * size);
            }
            let mut out = Set::default();
            let sides = match fences {
                Some((open, close)) => {
                    let need = if display { 2.39 } else { 1.01 } * size;
                    [fence(*open, need, size), fence(*close, need, size)]
                }
                None => [fence('.', 0., size), fence('.', 0., size)],
            };
            let [open, close] = sides;
            let width = open.formula.width;
            if fences.is_some() {
                out.put(open, 0., 0.);
            }
            out.put(body, width, 0.);
            let right = width + inner;
            out.formula.width = right + close.formula.width;
            if fences.is_some() {
                out.put(close, right, 0.);
            }
            out
        }
        Node::Root(index, inside) => {
            let inside = set(inside, Style { cramped: true, ..style });
            let rule = RULE * size;
            let clear = rule + if style.level == 0 { X_HEIGHT * size } else { rule } / 4.;
            let need = inside.height() + clear + rule;
            let sizes = ["n", "so", "lo", "s3", "s4"].map(|face| glyph(face, '√', size));
            let surd = sizes.into_iter().find(|set| set.height() >= need - 0.002).or_else(|| pieces('√').map(|parts| tall(parts, need, size)));
            let surd = surd.unwrap_or_default();
            let clear = clear + (surd.height() - need).max(0.) / 2.;
            let top = inside.formula.above + clear + rule;
            let (width, height) = (surd.formula.width, surd.height());
            let mut out = Set::default();
            let index = index.as_ref().map(|index| set(index, Style { level: 3, cramped: style.cramped }));
            let shift = index.as_ref().map_or(0., |index| (index.formula.width - 0.6 * width).max(0.));
            if let Some(index) = index {
                let left = shift + 0.6 * width - index.formula.width;
                out.put(index, left, top - height + 0.55 * height);
            }
            let y = top - surd.formula.above;
            out.put(surd, shift, y);
            let long = inside.formula.width;
            out.put(inside, shift + width, 0.);
            out.rule(shift + width - 0.03 * size, top - rule, long + 0.03 * size, rule);
            out.formula.above += rule;
            out
        }
        Node::Script(base, down, up) => scripts(base, down.as_deref(), up.as_deref(), style),
        Node::Fence(open, body, close) => {
            let first = row(body, style, 0.);
            let tallest = (first.formula.above - AXIS * size).max(first.formula.below + AXIS * size) * 2.;
            let need = (tallest * 0.901).max(tallest - 0.3);
            let inside = if body.iter().any(|node| matches!(node, Node::Middle(_))) { row(body, style, need) } else { first };
            let mut out = Set::default();
            for part in [fence(*open, need, size), inside, fence(*close, need, size)] {
                let x = out.formula.width;
                let width = part.formula.width;
                out.put(part, x, 0.);
                out.formula.width = x + width;
            }
            out
        }
        Node::Accent(ch, inside, wide) => {
            let letter = match &**inside {
                Node::Row(list) if list.len() == 1 => &list[0],
                other => other,
            };
            let skew = if let Node::Char(_, ch, _) = letter { skew(*ch) * size } else { 0. };
            let inside = set(inside, Style { cramped: true, ..style });
            let width = inside.formula.width - inside.lean;
            let faces: &[&'static str] = if *wide { &["n", "so", "lo", "s3", "s4"] } else { &["n"] };
            let ink = |face: &str| metric(face, *ch).map(|metric| (metric.left * size, metric.right * size));
            let face = faces.iter().rev().find(|face| ink(face).is_some_and(|(left, right)| right - left <= width)).unwrap_or(&"n");
            let (left, right) = ink(face).unwrap_or_default();
            let mut accent = glyph(face, *ch, size);
            accent.formula.width = 0.;
            let lift = (inside.formula.above - X_HEIGHT * size).max(0.);
            let (lean, single) = (inside.lean, inside.single);
            let mut out = Set { lean, single, ..Set::default() };
            out.put(inside, 0., 0.);
            out.put(accent, (width - left - right) / 2. + skew, lift);
            out
        }
        Node::Along(ch, inside, over) => along(*ch, inside, *over, style),
        Node::Stack(base, under, over) => {
            let part = |node: &Option<Box<Node>>| node.as_ref().map(|node| set(node, style.script(false)));
            stack(set(base, style), part(under), part(over), size)
        }
        Node::Table { rows, aligns, row_gap, column_gap, level } => {
            let style = Style { level: if *level < 2 { *level } else { style.script(false).level }, cramped: false };
            let style = Style { level: if size < 1. { 2 } else { style.level }, ..style };
            table(rows, aligns, *row_gap, *column_gap, style)
        }
        Node::Ghost(inside, wide, high) => {
            let set = set(inside, style).formula;
            let pick = |yes: bool, value: f32| if yes { value } else { 0. };
            let formula = Formula { width: pick(*wide, set.width), above: pick(*high, set.above), below: pick(*high, set.below), ..Formula::default() };
            Set { formula, ..Set::default() }
        }
        Node::Framed(inside) => {
            let inside = set(inside, Style { level: 0, ..style });
            let (pad, line) = (0.3 * size, 0.0625 * size);
            let (width, above, below) = (inside.formula.width + pad * 2., inside.formula.above + pad, inside.formula.below + pad);
            let mut out = Set::default();
            out.put(inside, pad, 0.);
            for (x, y, w, h) in [(0., above - line, width, line), (0., -below, width, line), (0., -below, line, above + below), (width - line, -below, line, above + below)] {
                out.rule(x, y, w, h);
            }
            out
        }
    }
}

fn along(ch: char, inside: &Node, over: bool, style: Style) -> Set {
    let size = style.size();
    // An arrow with its text over it.
    if "⟶⟵".contains(ch) {
        let label = set(inside, style.script(false));
        let width = (label.formula.width + 0.6 * size).max(1.5 * size);
        let mut arrow = Set::default();
        let head = glyph("n", if ch == '⟶' { '→' } else { '←' }, size);
        let from = if ch == '⟶' { width - head.formula.width } else { 0. };
        arrow.put(head, from, 0.);
        arrow.rule(0.05 * size, AXIS * size - 0.02 * size, width - 0.1 * size, 0.04 * size);
        return stack(arrow, None, Some(label), size);
    }
    let inside = set(inside, Style { cramped: over || style.cramped, ..style });
    let (width, above, below) = (inside.formula.width, inside.formula.above, inside.formula.below);
    let mut out = Set::default();
    out.put(inside, 0., 0.);
    let rule = RULE * size;
    match ch {
        '─' => out.rule(0., if over { above + 3. * rule } else { -below - 4. * rule }, width, rule),
        '}' => {
            let piece = |ch| glyph("s4", ch, size);
            // Left end, middle halves, right end, and what goes on between them.
            let ends = if over { ['\u{e150}', '\u{e153}', '\u{e152}', '\u{e151}'] } else { ['\u{e152}', '\u{e151}', '\u{e150}', '\u{e153}'] };
            let [left, half, other, right] = ends.map(piece);
            let brace = [&left, &half, &other, &right];
            let need = width.max(brace.iter().map(|set| set.formula.width).sum());
            let y = if over { above + 0.045 * size } else { -below - 0.591 * size };
            let middle = need / 2.;
            let from = (width - need) / 2.;
            let (half_width, right_width) = (half.formula.width, right.formula.width);
            let bar = metric("s4", '\u{e154}').map_or((0.12, 0.), |bar| (bar.above * size, -bar.below * size));
            let bottom = brace.iter().map(|set| -set.formula.below).fold(f32::MAX, f32::min);
            let spans = [(left.formula.width, middle - half_width), (middle + other.formula.width, need - right_width)];
            for (set, x) in [(left, 0.), (half, middle - half_width), (other, middle), (right, need - right_width)] {
                out.put(set, from + x, y - bottom);
            }
            for (start, end) in spans.into_iter().filter(|(start, end)| end > start) {
                out.rule(from + start - 0.02 * size, y - bottom + bar.1, end - start + 0.04 * size, bar.0 - bar.1);
            }
            let side = if over { &mut out.formula.above } else { &mut out.formula.below };
            *side = if over { above } else { below } + 0.491 * size;
        }
        _ => {
            let head = glyph("n", ch, size);
            let head_width = head.formula.width;
            let need = width.max(head_width);
            let y = above + 0.1 * size - (AXIS - 0.24) * size;
            out.put(head, if ch == '→' { width - head_width } else { 0. }, y);
            out.rule(0.05 * size, y + AXIS * size - 0.02 * size, need - 0.1 * size, 0.04 * size);
        }
    }
    out
}

fn table(rows: &[Vec<Node>], aligns: &[char], row_gap: f32, column_gap: f32, style: Style) -> Set {
    let size = style.size();
    let cells: Vec<Vec<Set>> = rows.iter().map(|row| row.iter().map(|cell| set(cell, style)).collect()).collect();
    let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<f32> = (0..columns).map(|at| cells.iter().filter_map(|row| row.get(at)).map(|cell| cell.formula.width).fold(0., f32::max)).collect();
    let extent = |row: &[Set], side: fn(&Formula) -> f32, least: f32| row.iter().map(|cell| side(&cell.formula)).fold(least * size, f32::max);
    let heights: Vec<(f32, f32)> = cells.iter().map(|row| (extent(row, |set| set.above, 0.75), extent(row, |set| set.below, 0.25))).collect();
    let total: f32 = heights.iter().map(|(above, below)| above + below).sum::<f32>() + row_gap * size * cells.len().saturating_sub(1) as f32;
    let top = AXIS * size + total / 2.;
    let mut out = Set::default();
    let mut y = top;
    for (row, (above, below)) in cells.into_iter().zip(heights) {
        y -= above;
        let mut x = 0.;
        for (at, cell) in row.into_iter().enumerate() {
            let free = widths[at] - cell.formula.width;
            let left = match aligns.get(at) {
                Some('l') => 0.,
                Some('r') => free,
                _ => free / 2.,
            };
            // Pairs of aligned columns touch, and `&=` keeps the space of its sign.
            let sign = matches!(rows.first().and_then(|row| row.get(at)), Some(Node::Row(list)) if column_gap < 0. && list.first().is_some_and(|node| class_of(node) == Rel));
            let lead = if sign && at % 2 == 1 { 5. / 18. * size } else { 0. };
            out.put(cell, x + lead + left, y);
            x += widths[at] + lead + if column_gap >= 0. { column_gap * size } else if at % 2 == 1 { 2. * size } else { 0. };
        }
        y -= below + row_gap * size;
    }
    out.formula.above = top;
    out.formula.below = total - top;
    out
}

/// The formula, or its source in red when it cannot be read.
pub(crate) fn typeset(source: &str, display: bool) -> Formula {
    read(source, display).unwrap_or_else(|| Formula { bad: true, ..painted(text(source.trim(), 1.), RED).formula })
}

/// A command that a note defines.
struct Macro {
    arguments: usize,
    /// What the first one is when it is not written.
    default: Option<String>,
    body: String,
}

type Macros = HashMap<String, Macro>;

thread_local! {
    /// As in the original, what a formula defines is for all that are drawn after it.
    static MACROS: RefCell<Macros> = RefCell::default();
}

impl Reader<'_> {
    /// The command that is being defined: `\R` or `{\R}`.
    fn defined(&mut self) -> Read<String> {
        let inside = self.eat("{");
        let name = if self.eat("\\") { self.name() } else { return Err(Bad) };
        if name.is_empty() || inside && !self.eat("}") { Err(Bad) } else { Ok(name) }
    }

    /// Reads a definition, after its command.
    fn definition(&mut self, command: &str) -> Read<(String, Macro)> {
        let star = matches!(command, "newcommand" | "renewcommand" | "DeclareMathOperator") && self.eat("*");
        let name = self.defined()?;
        let mut made = Macro { arguments: 0, default: None, body: String::new() };
        match command {
            "let" => {
                self.eat("=");
                made.body = if self.eat("\\") { format!("\\{}", self.name()) } else { self.next().ok_or(Bad)?.to_string() };
                return Ok((name, made));
            }
            "def" => {
                while self.eat(&format!("#{}", made.arguments + 1)) {
                    made.arguments += 1;
                }
                if self.peek() != Some('{') {
                    return Err(Bad);
                }
            }
            "DeclareMathOperator" => {
                made.body = format!("\\operatorname{}{{{}}}", if star { "*" } else { "" }, self.raw()?);
                return Ok((name, made));
            }
            _ => {
                let arguments = self.option()?.map(|count| count.trim().parse().ok().filter(|count| *count < 10).ok_or(Bad));
                made.arguments = arguments.transpose()?.unwrap_or(0);
                made.default = self.option()?;
            }
        }
        made.body = self.raw()?;
        Ok((name, made))
    }

    /// What a command stands for with the arguments that follow it.
    fn call(&mut self, known: &Macro) -> Read<String> {
        let mut arguments = Vec::with_capacity(known.arguments);
        if let Some(default) = known.default.as_ref().filter(|_| known.arguments > 0) {
            arguments.push(self.option()?.unwrap_or_else(|| default.clone()));
        }
        while arguments.len() < known.arguments {
            self.peek().ok_or(Bad)?;
            let command = self.rest.starts_with('\\');
            arguments.push(if command { self.next(); format!("\\{} ", self.name()) } else { self.raw()? });
        }
        let mut parts = known.body.split('#');
        let mut out = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let argument = part.chars().next().and_then(|digit| digit.to_digit(10)).and_then(|at| arguments.get((at as usize).checked_sub(1)?));
            out.push_str(argument.ok_or(Bad)?);
            out.push_str(&part[1..]);
        }
        // Its last command does not join the letters that follow.
        out.push(' ');
        Ok(out)
    }
}

/// The formula with what it defines taken out, and with every defined command replaced.
fn expand(source: &str, macros: &mut Macros) -> Read<String> {
    let mut text = source.to_owned();
    let (mut at, mut calls) = (0, 0);
    while let Some(found) = text[at..].find(['\\', '%']) {
        let start = at + found;
        if text[start..].starts_with('%') {
            at = start + text[start..].find('\n').unwrap_or(text.len() - start);
            continue;
        }
        let mut reader = Reader { rest: &text[start + 1..], letters: Letters::Math, depth: 0 };
        let name = reader.name();
        let put = match name.as_str() {
            "newcommand" | "renewcommand" | "def" | "let" | "DeclareMathOperator" => {
                let (name, made) = reader.definition(&name)?;
                macros.insert(name, made);
                String::new()
            }
            // No equation has a number to go to.
            "ref" | "eqref" => {
                reader.raw()?;
                if name == "ref" { "\\text{???}" } else { "\\text{(???)}" }.to_owned()
            }
            _ => match macros.get(&name) {
                Some(known) => reader.call(known)?,
                None => {
                    // Text stays as written.
                    if matches!(name.as_str(), "text" | "mbox" | "textrm" | "textbf" | "textit" | "textsf" | "texttt") {
                        reader.raw().ok();
                    }
                    at = text.len() - reader.rest.len();
                    continue;
                }
            },
        };
        let end = text.len() - reader.rest.len();
        text.replace_range(start..end, &put);
        at = start;
        // The limits of MathJax, for what never ends.
        calls += 1;
        if calls > 1000 || text.len() > 5 * 1024 + source.len() {
            return Err(Bad);
        }
    }
    Ok(text)
}

fn read(source: &str, display: bool) -> Option<Formula> {
    let source = MACROS.with_borrow_mut(|macros| expand(source, macros)).ok()?;
    let list = parse(&source, 0).ok()?;
    let mut out = row(&list, Style { level: u8::from(!display), cramped: false }, 0.);
    if !display {
        out.formula.glyphs.retain(|glyph| !glyph.tag);
    }
    out.formula.above = out.formula.above.max(0.);
    out.formula.below = out.formula.below.max(0.);
    Some(out.formula)
}

/// Range, source and whether it goes on its own line, of the formulas of a text.
pub(crate) fn formulas(text: &str) -> Vec<(Range<usize>, Range<usize>, bool)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find(['$', '\\', '`']) {
        let start = at + found;
        let rest = &text[start..];
        if rest.starts_with('\\') {
            at = start + 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            continue;
        }
        if rest.starts_with('`') {
            // Code goes first.
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            at = start + ticks + rest[ticks..].find(&rest[..ticks]).map_or(0, |end| end + ticks);
            continue;
        }
        let sign = if rest.starts_with("$$") { "$$" } else { "$" };
        let body = &rest[sign.len()..];
        let closes = |end: usize| {
            let inside = &body[..end];
            let after = body[end + sign.len()..].chars().next();
            let tight = !inside.starts_with(char::is_whitespace) && !inside.ends_with(char::is_whitespace) && !after.is_some_and(|c| c.is_ascii_digit());
            !inside.trim().is_empty() && (sign == "$$" || (tight && !inside.contains('\n')))
        };
        let free = |end: &usize| (end - body[..*end].trim_end_matches('\\').len()) % 2 == 0;
        match body.match_indices(sign).map(|(end, _)| end).find(free).filter(|end| closes(*end)) {
            Some(end) => {
                let inner = start + sign.len()..start + sign.len() + end;
                at = inner.end + sign.len();
                out.push((start..at, inner, sign == "$$"));
            }
            None => at = start + sign.len(),
        }
    }
    out
}

/// Colors of the source of a formula, with its `$`.
pub(crate) fn colors(text: &str) -> Vec<(Range<usize>, HighlightKind)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(ch) = text[at..].chars().next() {
        let rest = &text[at..];
        let run = |part: fn(char) -> bool| rest.find(|c| !part(c)).unwrap_or(rest.len());
        let (len, kind) = match ch {
            '$' => (1, Some(HighlightKind::MathMark)),
            '\\' => {
                let name = rest[1..].find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len() - 1);
                (1 + if name == 0 { rest[1..].chars().next().map_or(0, char::len_utf8) } else { name }, Some(HighlightKind::Operator))
            }
            '%' if text.contains('\n') => (rest.find('\n').unwrap_or(rest.len()), Some(HighlightKind::Comment)),
            'a'..='z' | 'A'..='Z' => (run(|c| c.is_ascii_alphanumeric()), Some(HighlightKind::Property)),
            '0'..='9' => (run(|c| c.is_ascii_digit() || c == '.'), Some(HighlightKind::Value)),
            '{' | '}' | '[' | ']' | '(' | ')' => (1, Some(HighlightKind::HtmlTag)),
            '^' | '_' | '&' => (1, Some(HighlightKind::Operator)),
            _ => (ch.len_utf8(), (!ch.is_ascii()).then_some(HighlightKind::Operator)),
        };
        out.extend(kind.map(|kind| (at..at + len, kind)));
        at += len;
    }
    out
}

/// A formula of several lines in one, without its comments.
pub(crate) fn one_line(source: &str) -> String {
    let lines = source.lines().map(|line| {
        let end = line.match_indices('%').map(|(at, _)| at).find(|at| !line[..*at].ends_with('\\'));
        line[..end.unwrap_or(line.len())].trim_start_matches(['>', ' ', '\t']).trim_end()
    });
    lines.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Left end and baseline of each sign, in pixels at 16 px, measured in the original.
    #[test]
    fn signs_land_where_the_original_puts_them() {
        let place = |source: &str, display: bool, ch: char| {
            let formula = typeset(source, display);
            let glyph = formula.glyphs.iter().find(|glyph| glyph.ch == ch).unwrap();
            (glyph.x * 16., glyph.y * 16.)
        };
        let cases = [
            ("x^2", false, '2', 9.66, 5.8),
            (r"\frac{a}{b}", false, '𝑎', 3.52, 6.5),
            (r"\frac{a}{b}", false, '𝑏', 4.08, -5.35),
            (r"\sqrt{x+1}", false, '𝑥', 13.64, 0.),
            (r"\sum_{i=1}^n i", false, '𝑛', 17.41, 7.64),
            (r"\sum_{i=1}^n i", false, '=', 21.3, -4.55),
            ("f'(x)", false, '′', 10.16, 5.8),
            (r"\left(\frac{1}{2}\right)", false, '1', 10.83, 6.5),
            (r"\int_0^\infty e^{-x^2}\,dx", true, '∞', 16.71, 17.4),
            (r"\int_0^\infty e^{-x^2}\,dx", true, '0', 9.4, -14.3),
            (r"\int_0^\infty e^{-x^2}\,dx", true, '𝑑', 63.09, 0.),
            (r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}", true, '𝑑', 36.22, -11.2),
            (r"\begin{cases} x & y \\ -x & z \end{cases}", true, '𝑦', 49.6, 9.6),
            (r"\lim_{n \to \infty} \hat{x}_n", true, '→', 6.78, -9.6),
            (r"\begin{aligned} a &= b + c \end{aligned}", true, '𝑏', 29.76, 0.),
        ];
        for (source, display, ch, x, y) in cases {
            let (found_x, found_y) = place(source, display, ch);
            assert!((found_x - x).abs() < 0.6 && (found_y - y).abs() < 0.6, "{ch} of {source}: {found_x} {found_y}, not {x} {y}");
        }
    }

    #[test]
    fn tags_go_at_the_right_end() {
        let tags = |source: &str| typeset(source, true).glyphs.into_iter().filter(|glyph| glyph.tag).map(|glyph| (glyph.ch, glyph.y < 0.)).collect::<Vec<_>>();
        assert_eq!(tags(r"x \tag{1}"), [('(', false), ('1', false), (')', false)]);
        assert_eq!(tags(r"x \tag*{A}"), [('A', false)]);
        assert_eq!(tags(r"\begin{align} a &= b \\ c &= d \tag{3} \end{align}"), [('(', true), ('3', true), (')', true)]);
        assert_eq!(typeset(r"x \tag{1}", true).width, typeset("x", true).width);
        assert!(typeset(r"x \tag{1}", false).glyphs.iter().all(|glyph| !glyph.tag));
    }

    #[test]
    fn notes_define_commands() {
        let mut macros = Macros::new();
        let mut read = |source: &str| expand(source, &mut macros).ok().map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "));
        assert_eq!(read(r"\newcommand{\R}{\mathbb{R}} x \in \R").as_deref(), Some(r"x \in \mathbb{R}"));
        assert_eq!(read(r"\R x \Re").as_deref(), Some(r"\mathbb{R} x \Re"));
        assert_eq!(read(r"\newcommand\norm[1]{\lVert #1 \rVert} \norm{v} \norm\R").as_deref(), Some(r"\lVert v \rVert \lVert \mathbb{R} \rVert"));
        assert_eq!(read(r"\newcommand{\opt}[2][z]{#1+#2} \opt{q} \opt[r]{s}").as_deref(), Some("z+q r+s"));
        assert_eq!(read(r"\def\foo#1{a+#1} \foo b^2 \text{\foo}").as_deref(), Some(r"a+b ^2 \text{\foo}"));
        assert_eq!(read(r"\DeclareMathOperator{\sen}{sen} \sen x").as_deref(), Some(r"\operatorname{sen} x"));
        assert_eq!(read(r"\let\all=\forall \all").as_deref(), Some(r"\forall"));
        for source in [r"\def\a{\a}\a", r"\def\b#1{\b{#1#1}}\b{xx}", r"\norm", r"\newcommand", r"\def\c#2{x}", r"\newcommand{\d}{#1}\d", r"\newcommand{\e}{#ñ}\e"] {
            assert_eq!(read(source), None, "{source}");
        }
    }

    #[test]
    fn what_is_a_formula() {
        let found = |text: &str| formulas(text).into_iter().map(|(_, inner, _)| text[inner].to_owned()).collect::<Vec<_>>();
        assert_eq!(found("a $x$ b $ no $ c $5 y$ \\$z\\$ `$q$` $$y$$"), ["x", "5 y", "y"]);
        assert_eq!(found("cuesta $5 y $6"), Vec::<String>::new());
        assert_eq!(found("$ñ$ $a$2 i $\\{x\\}$ `$x"), ["ñ", "\\{x\\}"]);
    }

    #[test]
    fn bad_formulas_do_not_break() {
        for source in ["{", "}", "\\frac{a}", "x^", "x^2^3", "a & b", "\\left(", "\\begin{a}", "\\", "ñ\\text{", "\\sqrt[", "\\color{ñ}{x}"] {
            assert!(typeset(source, true).bad, "{source}");
        }
        assert!(typeset(&"{".repeat(5000), true).bad);
        assert!(!typeset(r"\nada x \text{años} \underbrace{x}_y \left\{ \frac{\frac{\frac{a}{b}}{c}}{\frac{\frac{a}{b}}{d}} \middle| x \right. ", true).bad);
        assert_eq!(one_line("> a % b\n> c \\% d"), "a c \\% d");
    }
}
