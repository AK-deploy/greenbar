//! Turns the text of cells into a [`Program`]: one flat byte string holding
//! every value, every formula in postfix order, and the order to run them in.

use crate::cell::{self, Pos};
use crate::func::Func;
use crate::value::Fault;
use crate::{date, num};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};

/// The most cells one sheet may hold.
pub const MAX_CELLS: usize = 1_000;
/// The longest text one cell may hold, in bytes.
pub const MAX_TEXT: usize = 1_024;
/// The largest range one formula may name.
pub const MAX_RANGE: usize = 4_096;
/// The deepest nesting of brackets and calls.
const MAX_DEPTH: usize = 32;

/// A slot number meaning "this cell is empty".
pub(crate) const EMPTY_SLOT: u16 = u16::MAX;

pub(crate) mod op {
    pub const NUM: u8 = 1;
    pub const BOOL: u8 = 2;
    pub const TEXT: u8 = 3;
    pub const CELL: u8 = 4;
    pub const RANGE: u8 = 5;
    pub const MISSING: u8 = 6;
    pub const NEG: u8 = 7;
    pub const PERCENT: u8 = 8;
    pub const ADD: u8 = 9;
    pub const SUB: u8 = 10;
    pub const MUL: u8 = 11;
    pub const DIV: u8 = 12;
    pub const POW: u8 = 13;
    pub const EQ: u8 = 14;
    pub const NE: u8 = 15;
    pub const LT: u8 = 16;
    pub const LE: u8 = 17;
    pub const GT: u8 = 18;
    pub const GE: u8 = 19;
    pub const CALL: u8 = 20;
    pub const FAULT: u8 = 21;
    pub const ARRAY: u8 = 22;
}

pub(crate) mod kind {
    pub const TEXT: u8 = 0;
    pub const NUM: u8 = 1;
    pub const BOOL: u8 = 2;
    pub const FORMULA: u8 = 3;
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    TooManyCells,
    TextTooLong,
    TooDeep,
    RangeTooLarge,
    Syntax(String),
    UnknownFunction(String),
    WrongArguments(&'static str),
    UnknownSheet(String),
    /// The cell needs its own answer to work out its answer.
    Circular,
    DuplicateCell,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompileError {
    pub pos: Pos,
    pub problem: Problem,
}

impl core::fmt::Display for Problem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Problem::TooManyCells => write!(f, "more than {MAX_CELLS} cells"),
            Problem::TextTooLong => write!(f, "longer than {MAX_TEXT} characters"),
            Problem::TooDeep => write!(f, "nested too deeply"),
            Problem::RangeTooLarge => write!(f, "range is too large"),
            Problem::Syntax(what) => write!(f, "{what}"),
            Problem::UnknownFunction(name) => write!(f, "{name} is not supported"),
            Problem::WrongArguments(name) => write!(f, "wrong number of values in {name}"),
            Problem::UnknownSheet(name) => write!(f, "no sheet called {name}"),
            Problem::Circular => write!(f, "refers to itself"),
            Problem::DuplicateCell => write!(f, "appears twice"),
        }
    }
}

/// What a cell's text means before any formula runs.
#[derive(Clone, PartialEq, Debug)]
pub enum Literal<'a> {
    Text(&'a str),
    Num(i128),
    Bool(bool),
    Formula(&'a str),
}

/// Reads a cell the way a spreadsheet reads typing: `30%` and `2026-12-31` are
/// numbers, `'30%` is text, anything after `=` is a formula.
pub fn read_literal(text: &str) -> Literal<'_> {
    if let Some(formula) = text.strip_prefix('=') {
        return Literal::Formula(formula);
    }
    if let Some(quoted) = text.strip_prefix('\'') {
        return Literal::Text(quoted);
    }
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        return Literal::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return Literal::Bool(false);
    }
    match read_number(trimmed) {
        Some(n) => Literal::Num(n),
        None => Literal::Text(text),
    }
}

fn read_number(text: &str) -> Option<i128> {
    if let Some(serial) = read_iso_date(text) {
        return Some(num::from_int(serial));
    }
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (percent, text) = match text.strip_suffix('%') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let n = num::parse(text)?;
    let n = if percent { num::mul_div(n, 1, 100)? } else { n };
    Some(if negative { -n } else { n })
}

fn read_iso_date(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let part = |r: core::ops::Range<usize>| text.get(r)?.parse::<u16>().ok();
    let (y, m, d) = (part(0..4)? as i64, part(5..7)? as i64, part(8..10)? as i64);
    let serial = date::from_civil(y, m, d);
    (date::to_civil(serial) == (y, m, d)).then_some(serial)
}

/// Compiles a sheet. `cells` need not be sorted. `sheets` names the sheets, in
/// the order positions number them.
pub fn compile(cells: &[(Pos, &str)], sheets: &[&str]) -> Result<Vec<u8>, CompileError> {
    let mut sorted: Vec<(Pos, &str)> = cells
        .iter()
        .copied()
        .filter(|(_, text)| !text.is_empty())
        .collect();
    sorted.sort_unstable_by_key(|(pos, _)| *pos);
    if let Some(w) = sorted.windows(2).find(|w| w[0].0 == w[1].0) {
        return Err(CompileError {
            pos: w[0].0,
            problem: Problem::DuplicateCell,
        });
    }
    if sorted.len() > MAX_CELLS {
        return Err(CompileError {
            pos: sorted[MAX_CELLS].0,
            problem: Problem::TooManyCells,
        });
    }

    let grid = Grid::new(&sorted, sheets);
    let mut out = Vec::new();
    push_u16(&mut out, sorted.len() as u16);
    let mut needs: Vec<Option<Vec<u16>>> = Vec::with_capacity(sorted.len());

    for (at, text) in &sorted {
        let fail = |problem| CompileError { pos: *at, problem };
        if text.len() > MAX_TEXT {
            return Err(fail(Problem::TextTooLong));
        }
        out.extend_from_slice(&at.to_be_bytes());
        needs.push(None);
        match read_literal(text) {
            Literal::Text(t) => {
                out.push(kind::TEXT);
                push_bytes(&mut out, t.as_bytes());
            }
            Literal::Num(n) => {
                out.push(kind::NUM);
                out.extend_from_slice(&n.to_be_bytes());
            }
            Literal::Bool(b) => out.extend_from_slice(&[kind::BOOL, b as u8]),
            Literal::Formula(source) => {
                let mut parser = Parser {
                    src: source,
                    i: 0,
                    depth: 0,
                    at: *at,
                    grid: &grid,
                    code: Vec::new(),
                    needs: Vec::new(),
                };
                parser.formula().map_err(fail)?;
                out.push(kind::FORMULA);
                push_bytes(&mut out, &parser.code);
                *needs.last_mut().unwrap() = Some(parser.needs);
            }
        }
    }

    let order = run_order(&needs).map_err(|slot| CompileError {
        pos: sorted[slot].0,
        problem: Problem::Circular,
    })?;
    push_u16(&mut out, order.len() as u16);
    for slot in order {
        push_u16(&mut out, slot);
    }
    Ok(out)
}

/// Depth-first order in which every formula runs after the cells it reads.
fn run_order(needs: &[Option<Vec<u16>>]) -> Result<Vec<u16>, usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    let mut marks = vec![Mark::New; needs.len()];
    let mut order = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for root in 0..needs.len() {
        if needs[root].is_none() || marks[root] != Mark::New {
            continue;
        }
        marks[root] = Mark::Open;
        stack.push((root, 0));
        while let Some((slot, next)) = stack.last_mut() {
            let wants = needs[*slot].as_deref().unwrap_or(&[]);
            let Some(&dep) = wants.get(*next) else {
                marks[*slot] = Mark::Done;
                order.push(*slot as u16);
                stack.pop();
                continue;
            };
            *next += 1;
            let dep = dep as usize;
            if needs[dep].is_none() {
                continue;
            }
            match marks[dep] {
                Mark::Done => {}
                Mark::Open => return Err(dep),
                Mark::New => {
                    marks[dep] = Mark::Open;
                    stack.push((dep, 0));
                }
            }
        }
    }
    Ok(order)
}

fn push_u16(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_be_bytes());
}

fn push_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    push_u16(out, bytes.len() as u16);
    out.extend_from_slice(bytes);
}

/// Where the filled cells are, so references become slot numbers.
struct Grid<'a> {
    positions: Vec<Pos>,
    sheets: &'a [&'a str],
}

impl<'a> Grid<'a> {
    fn new(cells: &[(Pos, &str)], sheets: &'a [&'a str]) -> Self {
        Grid {
            positions: cells.iter().map(|(pos, _)| *pos).collect(),
            sheets,
        }
    }

    fn slot(&self, pos: Pos) -> u16 {
        self.positions
            .binary_search(&pos)
            .map_or(EMPTY_SLOT, |i| i as u16)
    }

    /// The last filled row of a sheet, to bound `A:A`.
    fn last_row(&self, sheet: u32) -> u32 {
        self.positions
            .iter()
            .map(|p| cell::split(*p))
            .filter(|(s, _, _)| *s == sheet)
            .map(|(_, row, _)| row)
            .max()
            .unwrap_or(0)
    }
}

struct Parser<'a> {
    src: &'a str,
    i: usize,
    depth: usize,
    /// The cell the formula sits in.
    at: Pos,
    grid: &'a Grid<'a>,
    code: Vec<u8>,
    needs: Vec<u16>,
}

/// A rectangle of cells; both ends are included.
struct Area {
    tab: u32,
    rows: (u32, u32),
    cols: (u32, u32),
    /// Written as whole columns, `A:C`.
    whole: bool,
}

enum Ref {
    Cell(u32, u32),
    Col(u32),
}

impl<'a> Parser<'a> {
    fn formula(&mut self) -> Result<(), Problem> {
        self.expr(0)?;
        self.space();
        match self.peek() {
            None => Ok(()),
            Some(c) => Err(self.unexpected(c)),
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.i..].chars().next()
    }

    fn space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += self.peek().map_or(0, char::len_utf8);
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.space();
        let hit = self.peek() == Some(c);
        self.i += if hit { c.len_utf8() } else { 0 };
        hit
    }

    fn unexpected(&self, c: char) -> Problem {
        match c {
            '&' => Problem::Syntax("joining text with & is not supported".to_string()),
            _ => Problem::Syntax(format!("unexpected {c}")),
        }
    }

    /// Precedence climbing: comparison 1, sum 2, product 3, power 4.
    fn expr(&mut self, min: u8) -> Result<(), Problem> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Problem::TooDeep);
        }
        self.unary()?;
        loop {
            self.space();
            let rest = &self.src.as_bytes()[self.i..];
            let (code, width, level) = match rest {
                [b'<', b'>', ..] => (op::NE, 2, 1),
                [b'<', b'=', ..] => (op::LE, 2, 1),
                [b'>', b'=', ..] => (op::GE, 2, 1),
                [b'<', ..] => (op::LT, 1, 1),
                [b'>', ..] => (op::GT, 1, 1),
                [b'=', ..] => (op::EQ, 1, 1),
                [b'+', ..] => (op::ADD, 1, 2),
                [b'-', ..] => (op::SUB, 1, 2),
                [b'*', ..] => (op::MUL, 1, 3),
                [b'/', ..] => (op::DIV, 1, 3),
                [b'^', ..] => (op::POW, 1, 4),
                _ => break,
            };
            if level <= min {
                break;
            }
            self.i += width;
            self.expr(level)?;
            self.code.push(code);
        }
        self.depth -= 1;
        Ok(())
    }

    /// Excel binds a leading minus tighter than `^`: `-2^2` is 4.
    fn unary(&mut self) -> Result<(), Problem> {
        // Every minus runs: people write `--` to turn TRUE into 1.
        let mut minuses = 0;
        loop {
            if self.eat('-') {
                minuses += 1;
            } else if !self.eat('+') {
                break;
            }
        }
        self.primary()?;
        self.code.extend((0..minuses).map(|_| op::NEG));
        while self.eat('%') {
            self.code.push(op::PERCENT);
        }
        Ok(())
    }

    fn primary(&mut self) -> Result<(), Problem> {
        self.space();
        let Some(c) = self.peek() else {
            return Err(Problem::Syntax("formula ends too soon".to_string()));
        };
        match c {
            '(' => {
                self.i += 1;
                self.expr(0)?;
                self.close()
            }
            '"' => self.string(),
            '{' => self.array(),
            '#' => self.fault(),
            '0'..='9' | '.' => self.number(),
            '\'' => {
                let tab = self.quoted_tab()?;
                self.reference_on(tab)
            }
            c if c.is_alphabetic() || c == '_' || c == '$' => self.name(),
            c => Err(self.unexpected(c)),
        }
    }

    fn close(&mut self) -> Result<(), Problem> {
        if self.eat(')') {
            Ok(())
        } else {
            Err(Problem::Syntax("missing )".to_string()))
        }
    }

    fn string(&mut self) -> Result<(), Problem> {
        let mut text = String::new();
        let mut chars = self.src[self.i + 1..].char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            if c != '"' {
                text.push(c);
            } else if chars.next_if(|(_, c)| *c == '"').is_some() {
                text.push('"');
            } else {
                self.i += at + 2;
                self.code.push(op::TEXT);
                push_bytes(&mut self.code, text.as_bytes());
                return Ok(());
            }
        }
        Err(Problem::Syntax("missing closing quote".to_string()))
    }

    fn number(&mut self) -> Result<(), Problem> {
        let b = self.src.as_bytes();
        let start = self.i;
        let digits = |mut i: usize| {
            while b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                i += 1;
            }
            i
        };
        self.i = digits(start);
        if matches!(b.get(self.i), Some(b'e' | b'E')) {
            let sign = matches!(b.get(self.i + 1), Some(b'+' | b'-')) as usize;
            let end = digits(self.i + 1 + sign);
            if end > self.i + 1 + sign {
                self.i = end;
            }
        }
        let text = &self.src[start..self.i];
        // 9.99E+307 is how people write "beyond every number", so it stays that.
        let n = num::parse(text)
            .or_else(|| text.contains(['e', 'E']).then_some(i128::MAX))
            .ok_or_else(|| {
                Problem::Syntax(format!("{text} is not a number this engine can hold"))
            })?;
        self.code.push(op::NUM);
        self.code.extend_from_slice(&n.to_be_bytes());
        Ok(())
    }

    /// `#N/A` and its kin. `#REF!` is what Excel leaves behind when a cell a
    /// formula needs is deleted, so a formula holding one is broken.
    fn fault(&mut self) -> Result<(), Problem> {
        let rest = &self.src[self.i..];
        let fault = Fault::ALL
            .iter()
            .find(|f| rest.starts_with(f.label()))
            .ok_or_else(|| self.unexpected('#'))?;
        if *fault == Fault::Ref {
            return Err(Problem::Syntax("points at a deleted cell".to_string()));
        }
        self.i += fault.label().len();
        self.code.extend_from_slice(&[op::FAULT, *fault as u8]);
        Ok(())
    }

    /// `{1,2;3,4}`: commas between columns, semicolons between rows.
    fn array(&mut self) -> Result<(), Problem> {
        self.i += 1;
        self.code.push(op::ARRAY);
        let shape = self.code.len();
        self.code.extend_from_slice(&[0; 4]);
        let (mut rows, mut cols, mut in_row) = (1u16, 0u16, 0u16);
        loop {
            self.element()?;
            in_row += 1;
            let ends_row = !self.eat(',');
            if ends_row && rows == 1 {
                cols = in_row;
            }
            if ends_row && in_row != cols {
                return Err(Problem::Syntax("uneven rows in { }".to_string()));
            }
            if ends_row && self.eat(';') {
                (rows, in_row) = (rows + 1, 0);
            } else if ends_row {
                break;
            }
        }
        if !self.eat('}') {
            return Err(Problem::Syntax("missing }".to_string()));
        }
        self.code[shape..shape + 2].copy_from_slice(&rows.to_be_bytes());
        self.code[shape + 2..shape + 4].copy_from_slice(&cols.to_be_bytes());
        Ok(())
    }

    fn element(&mut self) -> Result<(), Problem> {
        let negative = self.eat('-');
        self.space();
        match self.peek() {
            Some('"') if !negative => self.string(),
            Some('0'..='9' | '.') => {
                let at = self.code.len() + 1;
                self.number()?;
                if negative {
                    let n: [u8; 16] = self.code[at..].try_into().unwrap_or_default();
                    let n = -i128::from_be_bytes(n);
                    self.code[at..].copy_from_slice(&n.to_be_bytes());
                }
                Ok(())
            }
            _ => match self.word() {
                w if !negative && w.eq_ignore_ascii_case("true") => {
                    self.code.extend_from_slice(&[op::BOOL, 1]);
                    Ok(())
                }
                w if !negative && w.eq_ignore_ascii_case("false") => {
                    self.code.extend_from_slice(&[op::BOOL, 0]);
                    Ok(())
                }
                _ => Err(Problem::Syntax("only plain values go in { }".to_string())),
            },
        }
    }

    /// The tab named by `'Box office'!`, just past its opening quote.
    fn quoted_tab(&mut self) -> Result<u32, Problem> {
        let rest = &self.src[self.i + 1..];
        let end = rest
            .find("'!")
            .ok_or_else(|| Problem::Syntax("missing closing quote".to_string()))?;
        let name = rest[..end].replace("''", "'");
        self.i += end + 3;
        self.tab(&name)
    }

    fn tab(&self, name: &str) -> Result<u32, Problem> {
        self.grid
            .sheets
            .iter()
            .position(|s| s.eq_ignore_ascii_case(name))
            .map(|i| i as u32)
            .ok_or_else(|| Problem::UnknownSheet(name.to_string()))
    }

    fn word(&mut self) -> &'a str {
        let rest = &self.src[self.i..];
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '$')))
            .unwrap_or(rest.len());
        self.i += end;
        &rest[..end]
    }

    fn name(&mut self) -> Result<(), Problem> {
        let word = self.word();
        match self.peek() {
            Some('(') => {
                self.i += 1;
                self.call(word)
            }
            Some('!') => {
                self.i += 1;
                let tab = self.tab(word)?;
                self.reference_on(tab)
            }
            _ if word.eq_ignore_ascii_case("true") => {
                self.code.extend_from_slice(&[op::BOOL, 1]);
                Ok(())
            }
            _ if word.eq_ignore_ascii_case("false") => {
                self.code.extend_from_slice(&[op::BOOL, 0]);
                Ok(())
            }
            _ => {
                let area = self.area(word, cell::split(self.at).0)?;
                self.emit(area)
            }
        }
    }

    fn call(&mut self, name: &str) -> Result<(), Problem> {
        // Newer functions carry this prefix inside .xlsx files.
        let name = name.strip_prefix("_xlfn.").unwrap_or(name);
        let func = Func::from_name(name)
            .ok_or_else(|| Problem::UnknownFunction(name.to_ascii_uppercase()))?;
        if matches!(func, Func::Row | Func::Column | Func::Rows | Func::Columns) {
            return self.measure(func);
        }
        let mut count = 0usize;
        if !self.eat(')') {
            loop {
                self.space();
                if matches!(self.peek(), Some(',' | ')')) {
                    self.code.push(op::MISSING);
                } else {
                    self.expr(0)?;
                }
                count += 1;
                if !self.eat(',') {
                    break;
                }
            }
            self.close()?;
        }
        if !func.accepts(count) {
            return Err(Problem::WrongArguments(func.name()));
        }
        self.code
            .extend_from_slice(&[op::CALL, func as u8, count as u8]);
        Ok(())
    }

    /// `ROW`, `COLUMN`, `ROWS` and `COLUMNS` ask where cells are, not what they
    /// hold, so the answer is known now.
    fn measure(&mut self, func: Func) -> Result<(), Problem> {
        self.space();
        let area = match self.peek() {
            Some(')') if func.accepts(0) => {
                let (tab, row, col) = cell::split(self.at);
                Area {
                    tab,
                    rows: (row, row),
                    cols: (col, col),
                    whole: false,
                }
            }
            Some('\'') => {
                let tab = self.quoted_tab()?;
                let word = self.word();
                self.area(word, tab)?
            }
            _ => {
                let word = self.word();
                if self.peek() == Some('!') {
                    self.i += 1;
                    let tab = self.tab(word)?;
                    let word = self.word();
                    self.area(word, tab)?
                } else {
                    self.area(word, cell::split(self.at).0)?
                }
            }
        };
        self.close()?;
        let (height, width) = (area.rows.1 - area.rows.0 + 1, area.cols.1 - area.cols.0 + 1);
        let n = match func {
            Func::Rows if area.whole => 1_048_576,
            Func::Rows => height,
            Func::Columns => width,
            _ if height * width > 1 => {
                return Err(Problem::Syntax(format!("{} needs one cell", func.name())))
            }
            Func::Row => area.rows.0 + 1,
            _ => area.cols.0 + 1,
        };
        self.code.push(op::NUM);
        self.code
            .extend_from_slice(&num::from_int(n as i64).to_be_bytes());
        Ok(())
    }

    fn reference_on(&mut self, tab: u32) -> Result<(), Problem> {
        let word = self.word();
        let area = self.area(word, tab)?;
        self.emit(area)
    }

    fn read_ref(word: &str) -> Option<Ref> {
        let plain = word.replace('$', "");
        cell::parse_a1(&plain)
            .map(|(row, col)| Ref::Cell(row, col))
            .or_else(|| cell::parse_col(&plain).map(Ref::Col))
    }

    /// Reads the rest of `B2`, `B2:C9` or `B:C`, whose first word is `word`.
    fn area(&mut self, word: &str, tab: u32) -> Result<Area, Problem> {
        let unknown = |w: &str| Problem::Syntax(format!("{w} is not a cell"));
        let first = Self::read_ref(word).ok_or_else(|| unknown(word))?;
        if self.peek() != Some(':') {
            let Ref::Cell(row, col) = first else {
                return Err(unknown(word));
            };
            return Ok(Area {
                tab,
                rows: (row, row),
                cols: (col, col),
                whole: false,
            });
        }
        self.i += 1;
        let other = self.word();
        let last = Self::read_ref(other).ok_or_else(|| unknown(other))?;
        let ((r1, c1), (r2, c2), whole) = match (first, last) {
            (Ref::Cell(r1, c1), Ref::Cell(r2, c2)) => ((r1, c1), (r2, c2), false),
            (Ref::Col(c1), Ref::Col(c2)) => ((0, c1), (self.grid.last_row(tab), c2), true),
            _ => return Err(Problem::Syntax(format!("{word}:{other} is not a range"))),
        };
        Ok(Area {
            tab,
            rows: (r1.min(r2), r1.max(r2)),
            cols: (c1.min(c2), c1.max(c2)),
            whole,
        })
    }

    fn emit(&mut self, area: Area) -> Result<(), Problem> {
        let (height, width) = (area.rows.1 - area.rows.0 + 1, area.cols.1 - area.cols.0 + 1);
        if height as usize * width as usize > MAX_RANGE {
            return Err(Problem::RangeTooLarge);
        }
        if height * width == 1 {
            self.code.push(op::CELL);
        } else {
            self.code.push(op::RANGE);
            push_u16(&mut self.code, height as u16);
            push_u16(&mut self.code, width as u16);
        }
        for row in area.rows.0..=area.rows.1 {
            for col in area.cols.0..=area.cols.1 {
                let slot = cell::pos(area.tab, row, col).map_or(EMPTY_SLOT, |p| self.grid.slot(p));
                push_u16(&mut self.code, slot);
                if slot != EMPTY_SLOT && !self.needs.contains(&slot) {
                    self.needs.push(slot);
                }
            }
        }
        Ok(())
    }
}
