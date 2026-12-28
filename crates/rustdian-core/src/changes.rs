//! What changed between two versions of a note, line by line (Fase 6 spec, "Mostrar cambios").

use std::ops::Range;

/// Lines that stay in sight around a change.
const AROUND: usize = 3;
/// Longest comparison made in full, in pairs of lines.
/// shortcut: a longer one counts as one change, use a linear-space comparison if that ever shows.
const MOST_PAIRS: usize = 4_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangedLine {
    Same(String),
    /// The words that changed are marked.
    Old(Vec<(bool, String)>),
    New(Vec<(bool, String)>),
    Folded(Vec<String>),
}

/// Something both sides share, and what comes after it in each.
#[derive(Default)]
struct Block {
    same: String,
    old: String,
    new: String,
}

impl Block {
    fn changes(&self) -> bool {
        !self.old.is_empty() || !self.new.is_empty()
    }
}

/// The pairs that both lists share, in order.
fn shared<T: PartialEq>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    let head = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let (a, b) = (&old[head..], &new[head..]);
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(old, new)| old == new).count();
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    let mut pairs: Vec<_> = (0..head).map(|at| (at, at)).collect();
    if a.len() * b.len() <= MOST_PAIRS {
        let width = b.len() + 1;
        // The longest shared list from each pair to the end.
        let mut longest = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                longest[i * width + j] = if a[i] == b[j] {
                    longest[(i + 1) * width + j + 1] + 1
                } else {
                    longest[(i + 1) * width + j].max(longest[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                pairs.push((head + i, head + j));
                (i, j) = (i + 1, j + 1);
            } else if longest[(i + 1) * width + j] > longest[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..tail).map(|at| (old.len() - tail + at, new.len() - tail + at)));
    pairs
}

/// Both texts cut in blocks, given their pieces.
fn blocks(old: &[&str], new: &[&str]) -> Vec<Block> {
    let mut blocks = vec![Block::default()];
    let (mut i, mut j) = (0, 0);
    let end = (old.len(), new.len());
    for (at_old, at_new) in shared(old, new).into_iter().chain([end]) {
        if at_old > i || at_new > j {
            let last = blocks.last_mut().unwrap();
            last.old = old[i..at_old].concat();
            last.new = new[j..at_new].concat();
        }
        if (at_old, at_new) != end {
            if blocks.last().unwrap().changes() {
                blocks.push(Block::default());
            }
            blocks.last_mut().unwrap().same += old[at_old];
        }
        (i, j) = (at_old + 1, at_new + 1);
    }
    blocks
}

/// Joins two changes when what stays between them is shorter than both.
fn join_close_changes(blocks: &mut Vec<Block>) {
    let length = |block: &Block| block.old.chars().count().max(block.new.chars().count());
    let mut at = 1;
    let mut joined = false;
    while at < blocks.len() {
        let same = blocks[at].same.chars().count();
        if blocks[at].changes() && same <= length(&blocks[at - 1]) && same <= length(&blocks[at]) {
            let next = blocks.remove(at);
            let block = &mut blocks[at - 1];
            block.old += &format!("{}{}", next.same, next.old);
            block.new += &format!("{}{}", next.same, next.new);
            joined = true;
            at = at.saturating_sub(1).max(1);
        } else {
            at += 1;
        }
    }
    if !joined {
        return;
    }
    // What both sides of a joined change begin or end with is not a change.
    for at in 0..blocks.len() {
        let Block { same, old, new } = &mut blocks[at];
        if old.is_empty() || new.is_empty() {
            continue;
        }
        let head: usize = old.chars().zip(new.chars()).take_while(|(old, new)| old == new).map(|(c, _)| c.len_utf8()).sum();
        same.push_str(&old[..head]);
        old.drain(..head);
        new.drain(..head);
        let tail: usize = old.chars().rev().zip(new.chars().rev()).take_while(|(old, new)| old == new).map(|(c, _)| c.len_utf8()).sum();
        let tail = old.split_off(old.len() - tail);
        new.truncate(new.len() - tail.len());
        if !tail.is_empty() {
            if at + 1 == blocks.len() {
                blocks.push(Block::default());
            }
            blocks[at + 1].same.insert_str(0, &tail);
        }
    }
}

/// Moves lines that were only added, or only taken out, to where the text has a gap.
fn settle(blocks: &mut [Block]) {
    fn score(before: &str, after: &str) -> u8 {
        match () {
            _ if before.is_empty() || after.is_empty() => 6,
            _ if before.ends_with("\n\n") || before == "\n" || after.starts_with("\n\n") || after == "\n" => 5,
            _ => 4,
        }
    }
    fn last_line(text: &str) -> &str {
        text.split_inclusive('\n').next_back().unwrap_or_default()
    }
    for at in 0..blocks.len().saturating_sub(1) {
        let (left, right) = blocks.split_at_mut(at + 1);
        let (block, next) = (&mut left[at], &mut right[0]);
        let edit = match (block.old.is_empty(), block.new.is_empty()) {
            (false, true) => &mut block.old,
            (true, false) => &mut block.new,
            _ => continue,
        };
        if block.same.is_empty() || next.same.is_empty() || !block.same.ends_with('\n') || !edit.ends_with('\n') {
            continue;
        }
        let (mut before, mut change, mut after) = (block.same.clone(), edit.clone(), next.same.clone());
        while !before.is_empty() && last_line(&before) == last_line(&change) {
            let line = last_line(&change).to_owned();
            before.truncate(before.len() - line.len());
            change = format!("{line}{}", &change[..change.len() - line.len()]);
            after.insert_str(0, &line);
        }
        let mut best = (0, before.clone(), change.clone(), after.clone());
        loop {
            let points = score(&before, &change) + score(&change, &after);
            if points >= best.0 {
                best = (points, before.clone(), change.clone(), after.clone());
            }
            let line = change.split_inclusive('\n').next().unwrap_or_default().to_owned();
            if after.is_empty() || !after.starts_with(&line) {
                break;
            }
            before += &line;
            change = format!("{}{line}", &change[line.len()..]);
            after.drain(..line.len());
        }
        (_, block.same, *edit, next.same) = best;
    }
}

enum Step {
    Same(String),
    Old(String),
    New(String),
}

/// Takes out what one side ends with and the other begins with.
fn steps(blocks: Vec<Block>) -> Vec<Step> {
    fn overlap(first: &str, second: &str) -> usize {
        let ends = second.char_indices().map(|(at, _)| at).chain([second.len()]).skip(1);
        ends.filter(|&end| first.ends_with(&second[..end])).last().unwrap_or(0)
    }
    let mut steps = Vec::new();
    for Block { same, old, new } in blocks {
        if !same.is_empty() {
            steps.push(Step::Same(same));
        }
        let (forward, back) = (overlap(&old, &new), overlap(&new, &old));
        let enough = |length: usize| length > 0 && (length * 2 >= old.len() || length * 2 >= new.len());
        if forward >= back && enough(forward) {
            steps.push(Step::Old(old[..old.len() - forward].into()));
            steps.push(Step::Same(new[..forward].into()));
            steps.push(Step::New(new[forward..].into()));
        } else if back > forward && enough(back) {
            steps.push(Step::New(new[..new.len() - back].into()));
            steps.push(Step::Same(old[..back].into()));
            steps.push(Step::Old(old[back..].into()));
        } else {
            if !old.is_empty() {
                steps.push(Step::Old(old));
            }
            if !new.is_empty() {
                steps.push(Step::New(new));
            }
        }
    }
    steps
}

fn words(line: &str) -> Vec<&str> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut open = false;
    for (at, c) in line.char_indices() {
        match words.last_mut() {
            Some(word) if open && part(c) => word.end = at + 1,
            _ => words.push(at..at + c.len_utf8()),
        }
        open = part(c);
    }
    words.into_iter().map(|word| &line[word]).collect()
}

/// Both lines with their different words marked, if they look alike.
fn compared(old: &str, new: &str) -> Option<[Vec<(bool, String)>; 2]> {
    let count = |text: &str| text.chars().count();
    let blocks = blocks(&words(old), &words(new));
    let distance: usize = blocks.iter().map(|block| count(&block.old).max(count(&block.new))).sum();
    if distance * 2 >= count(old).max(count(new)) {
        return None;
    }
    let side = |pick: fn(&Block) -> &String| {
        let parts = blocks.iter().flat_map(|block| [(false, block.same.clone()), (true, pick(block).clone())]);
        parts.filter(|(_, text)| !text.is_empty()).collect()
    };
    Some([side(|block| &block.old), side(|block| &block.new)])
}

/// Collects the lines in the order they are shown.
#[derive(Default)]
struct Page {
    lines: Vec<ChangedLine>,
    same: Vec<String>,
    old: Vec<ChangedLine>,
    new: Vec<ChangedLine>,
}

impl Page {
    fn show_changes(&mut self) {
        self.lines.append(&mut self.old);
        self.lines.append(&mut self.new);
    }

    fn show_same(&mut self, last: bool) {
        let mut same = std::mem::take(&mut self.same);
        let first = self.lines.is_empty();
        if same.len() <= if first || last { 5 } else { 10 } {
            self.lines.extend(same.into_iter().map(ChangedLine::Same));
            return;
        }
        let tail = if first || !last { same.split_off(same.len() - AROUND) } else { Vec::new() };
        let folded = if first { std::mem::take(&mut same) } else { same.split_off(AROUND) };
        self.lines.extend(same.into_iter().map(ChangedLine::Same));
        self.lines.push(ChangedLine::Folded(folded));
        self.lines.extend(tail.into_iter().map(ChangedLine::Same));
    }

    fn pair(&mut self, old: Option<&str>, new: Option<&str>) {
        if old == new {
            self.show_changes();
            self.same.extend(old.map(str::to_owned));
            return;
        }
        self.show_same(false);
        let plain = |line: Option<&str>| line.filter(|line| !line.is_empty()).map(|line| (false, line.to_owned())).into_iter().collect();
        let (old, new) = match (old, new) {
            (Some(old), Some(new)) if !old.is_empty() && !new.is_empty() => {
                compared(old, new).map_or_else(|| (plain(Some(old)), plain(Some(new))), |[old, new]| (old, new))
            }
            _ => (plain(old), plain(new)),
        };
        self.old.push(ChangedLine::Old(old));
        self.new.push(ChangedLine::New(new));
    }
}

pub fn changed_lines(old: &str, new: &str) -> Vec<ChangedLine> {
    fn lines(text: &str) -> Vec<&str> {
        text.strip_suffix('\n').unwrap_or(text).split('\n').collect()
    }
    let ended = |text: &str| if text.ends_with('\n') { text.to_owned() } else { format!("{text}\n") };
    let (old, new) = (ended(old), ended(new));
    let mut blocks = blocks(&old.split_inclusive('\n').collect::<Vec<_>>(), &new.split_inclusive('\n').collect::<Vec<_>>());
    join_close_changes(&mut blocks);
    settle(&mut blocks);

    let mut page = Page::default();
    let mut steps = steps(blocks).into_iter().peekable();
    while let Some(step) = steps.next() {
        match step {
            Step::Same(text) => lines(&text).into_iter().for_each(|line| page.pair(Some(line), Some(line))),
            Step::New(text) => lines(&text).into_iter().for_each(|line| page.pair(None, Some(line))),
            Step::Old(old) => {
                let new = match steps.next_if(|next| matches!(next, Step::New(_))) {
                    Some(Step::New(new)) => new,
                    _ => {
                        lines(&old).into_iter().for_each(|line| page.pair(Some(line), None));
                        continue;
                    }
                };
                let (old, new) = (lines(&old), lines(&new));
                for at in 0..old.len().max(new.len()) {
                    page.pair(old.get(at).copied(), new.get(at).copied());
                }
            }
        }
    }
    page.show_changes();
    page.show_same(true);
    page.lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(old: &str, new: &str) -> String {
        let marked = |parts: Vec<(bool, String)>| parts.into_iter().map(|(mark, text)| if mark { format!("{{{text}}}") } else { text }).collect::<String>();
        let lines = changed_lines(old, new).into_iter().map(|line| match line {
            ChangedLine::Same(text) => format!(" {text}"),
            ChangedLine::Old(parts) => format!("-{}", marked(parts)),
            ChangedLine::New(parts) => format!("+{}", marked(parts)),
            ChangedLine::Folded(lines) => format!("~{}", lines.len()),
        });
        lines.collect::<Vec<_>>().join("/")
    }

    /// Every expected text was read in the original.
    #[test]
    fn changes_are_listed_as_in_the_original() {
        let rows = |from: usize, to: usize| (from..to).map(|n| format!("r{n}\n")).collect::<String>();
        let cases = [
            ("a uno\nb dos\nc", "a uno x\nb tres\nc", "-a uno/-b dos/+a uno{ x}/+b tres/ c"),
            ("a\nb", "a\nnuevo\nb", " a/-/+nuevo/ b"),
            ("a\nb", "a\nn1\nn2\nb", " a/-/-/+n1/+n2/ b"),
            ("x1 foo\nx2 foo\nz", "x1 bar\nz", "-x1 foo/-x2 foo/+x1 bar/+/ z"),
            ("a\nb\nc", "b\nc\na", "-a/+/ b/ c/-/+a"),
            ("", "a", "-/+a/ /-/+"),
            ("", "a\nb\nc", "-/-/-/+a/+b/+c/ /-/+"),
            ("x", "", "-x/+/ /-/+"),
            ("a\n", "a\nb\n", " a/-/+b"),
            ("a", "a\n", " a"),
            ("a\n\n", "a\n", " a/-/+"),
            ("a\nb\nc\nd", "a\nx\nc\ny", " a/-b/+x/ c/-d/+y/ "),
            ("a\n\nb\n\nc", "a\n\nz\n\nb\n\nc", " a/ /-/-/+z/+/ b/ / c"),
            ("a\nb\na\nb", "b\na\nb\na", "-/+b/ a/ b/ a/-b/+"),
            ("uno dos tres\nx", "nuevo\nuno dos tres cuatro\nx", "-uno dos tres/-/+nuevo/+uno dos tres cuatro/ x"),
            ("a uno dos\nb uno dos", "b uno dos\nc uno dos", "-{a} uno dos/-b/+{b} uno dos/+c/  uno dos"),
            ("uno  dos", "uno dos", "-uno { }dos/+uno dos"),
            ("uno dos tres cuatro", "cinco seis tres cuatro", "-{uno} {dos} tres cuatro/+{cinco} {seis} tres cuatro"),
            ("uno dos tres cuatro", "cinco seis siete cuatro", "-uno dos tres cuatro/+cinco seis siete cuatro"),
            ("año niño", "año niña", "-año niñ{o}/+año niñ{a}"),
            ("- [ ] tarea", "- [x] tarea", "-- [{ }] tarea/+- [{x}] tarea"),
            ("uno dos", "dos uno", "-uno dos/+dos uno"),
        ];
        for (old, new, expected) in cases {
            assert_eq!(shown(old, new), expected, "{old:?} → {new:?}");
        }
        assert_eq!(shown(&rows(0, 12), &rows(0, 12)), "~9/ r9/ r10/ r11");
        let tail = |n: usize| shown(&format!("A\n{}", rows(0, n)), &format!("B\n{}", rows(0, n)));
        assert_eq!((tail(5).as_str(), tail(6).as_str()), ("-A/+B/ r0/ r1/ r2/ r3/ r4", "-A/+B/ r0/ r1/ r2/~3"));
        let head = shown(&format!("{}A", rows(0, 6)), &format!("{}B", rows(0, 6)));
        assert_eq!(head, "~3/ r3/ r4/ r5/-A/+B");
        let between = |n: usize| shown(&format!("A\n{}B", rows(0, n)), &format!("A2\n{}B2", rows(0, n)));
        assert_eq!(between(11), "-A/+A2/ r0/ r1/ r2/~5/ r8/ r9/ r10/-B/+B2");
        assert!(!between(10).contains('~'));
    }
}
