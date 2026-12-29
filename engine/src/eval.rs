//! Runs a compiled [`Program`].

use crate::cell::Pos;
use crate::compile::{kind, op, EMPTY_SLOT};
use crate::func::Func;
use crate::lookup::{position, Condition, Find};
use crate::num::{self, Rounding};
use crate::value::{compare, Fault, Value};
use crate::date;
use alloc::vec::Vec;
use core::cmp::Ordering;

type Answer<'a> = Result<Value<'a>, Fault>;

/// A compiled sheet, checked and ready to run.
pub struct Program<'a> {
    slots: Vec<Slot<'a>>,
    order: &'a [u8],
}

struct Slot<'a> {
    pos: Pos,
    held: Held<'a>,
}

enum Held<'a> {
    Fixed(Value<'a>),
    Formula(&'a [u8]),
}

/// Every cell's value after a run.
pub struct Answers<'p, 'a> {
    program: &'p Program<'a>,
    values: Vec<Value<'a>>,
}

impl<'p, 'a> Answers<'p, 'a> {
    pub fn get(&self, pos: Pos) -> Value<'a> {
        match self.program.find(pos) {
            Some(slot) => self.values[slot],
            None => Value::Empty,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Pos, Value<'a>)> + '_ {
        self.program
            .slots
            .iter()
            .zip(&self.values)
            .map(|(slot, value)| (slot.pos, *value))
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    fn number(&mut self) -> Option<i128> {
        Some(i128::from_be_bytes(self.take(16)?.try_into().ok()?))
    }

    fn block(&mut self) -> Option<&'a [u8]> {
        let n = self.u16()?;
        self.take(n as usize)
    }

    fn text(&mut self) -> Option<&'a str> {
        core::str::from_utf8(self.block()?).ok()
    }
}

impl<'a> Program<'a> {
    /// Reads the bytes [`compile`](crate::compile()) made. `None` if they are damaged.
    pub fn load(bytes: &'a [u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        let count = r.u16()? as usize;
        let mut slots = Vec::with_capacity(count);
        for _ in 0..count {
            let pos = r.u32()?;
            let held = match r.u8()? {
                kind::TEXT => Held::Fixed(Value::Text(r.text()?)),
                kind::NUM => Held::Fixed(Value::Num(r.number()?)),
                kind::BOOL => Held::Fixed(Value::Bool(r.u8()? != 0)),
                kind::FORMULA => Held::Formula(r.block()?),
                _ => return None,
            };
            slots.push(Slot { pos, held });
        }
        let steps = r.u16()? as usize;
        let order = r.take(steps * 2)?;
        r.0.is_empty().then_some(Program { slots, order })
    }

    fn find(&self, pos: Pos) -> Option<usize> {
        self.slots.binary_search_by_key(&pos, |s| s.pos).ok()
    }

    /// Whether the cell holds a plain number, the only kind an input may replace.
    pub fn is_number(&self, pos: Pos) -> bool {
        self.find(pos)
            .is_some_and(|i| matches!(self.slots[i].held, Held::Fixed(Value::Num(_))))
    }

    pub fn is_formula(&self, pos: Pos) -> bool {
        self.find(pos)
            .is_some_and(|i| matches!(self.slots[i].held, Held::Formula(_)))
    }

    /// The cells a formula reads directly.
    pub fn reads(&self, pos: Pos) -> Vec<Pos> {
        let Some(Held::Formula(code)) = self.find(pos).map(|i| &self.slots[i].held) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut r = Reader(code);
        while let Some(code) = r.u8() {
            let count = match code {
                op::NUM => r.take(16).map(|_| 0),
                op::BOOL => r.take(1).map(|_| 0),
                op::CALL => r.take(2).map(|_| 0),
                op::TEXT => r.block().map(|_| 0),
                op::CELL => Some(1),
                op::RANGE => r.u16().zip(r.u16()).map(|(h, w)| h as usize * w as usize),
                _ => Some(0),
            };
            for _ in 0..count.unwrap_or(0) {
                if let Some(slot) = r.u16().and_then(|s| self.slots.get(s as usize)) {
                    found.push(slot.pos);
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Works out every cell. `inputs` replace the numbers typed in those cells;
    /// `now` is a Unix time, for `TODAY` and `NOW`.
    pub fn run(&self, inputs: &[(Pos, i128)], now: u64) -> Answers<'_, 'a> {
        let mut values: Vec<Value<'a>> = self
            .slots
            .iter()
            .map(|slot| match slot.held {
                Held::Fixed(value) => value,
                Held::Formula(_) => Value::Empty,
            })
            .collect();
        for (pos, n) in inputs {
            if let Some(slot) = self.find(*pos) {
                values[slot] = Value::Num(*n);
            }
        }
        let mut stack = Vec::new();
        for step in self.order.chunks_exact(2) {
            let slot = u16::from_be_bytes([step[0], step[1]]) as usize;
            let Some(Held::Formula(code)) = self.slots.get(slot).map(|s| &s.held) else {
                continue;
            };
            stack.clear();
            let machine = Machine {
                values: &values,
                now,
            };
            let answer = machine.formula(code, &mut stack);
            // A formula that points at an empty cell shows 0.
            values[slot] = match answer {
                Some(Value::Empty) => Value::Num(0),
                Some(value) => value,
                None => Value::Fault(Fault::Ref),
            };
        }
        Answers {
            program: self,
            values,
        }
    }
}

#[derive(Clone, Copy)]
enum Operand<'a> {
    One(Value<'a>),
    Range(Range<'a>),
    Missing,
}

#[derive(Clone, Copy)]
struct Range<'a> {
    rows: usize,
    cols: usize,
    slots: &'a [u8],
}

struct Machine<'m, 'a> {
    values: &'m [Value<'a>],
    now: u64,
}

impl<'m, 'a> Machine<'m, 'a> {
    /// `None` only if the byte code is damaged.
    fn formula(&self, code: &'a [u8], stack: &mut Vec<Operand<'a>>) -> Option<Value<'a>> {
        let mut r = Reader(code);
        while let Some(code) = r.u8() {
            let operand = match code {
                op::NUM => Operand::One(Value::Num(r.number()?)),
                op::BOOL => Operand::One(Value::Bool(r.u8()? != 0)),
                op::TEXT => Operand::One(Value::Text(r.text()?)),
                op::MISSING => Operand::Missing,
                op::CELL => Operand::One(self.slot(r.u16()?)),
                op::RANGE => {
                    let (rows, cols) = (r.u16()? as usize, r.u16()? as usize);
                    let slots = r.take(rows * cols * 2)?;
                    Operand::Range(Range { rows, cols, slots })
                }
                op::NEG | op::PERCENT => {
                    let n = self.one(stack.pop()?).number();
                    fold(n.and_then(|n| {
                        if code == op::NEG {
                            n.checked_neg().map(Value::Num).ok_or(Fault::Num)
                        } else {
                            num::mul_div(n, 1, 100).map(Value::Num).ok_or(Fault::Num)
                        }
                    }))
                }
                op::CALL => {
                    let func = Func::from_code(r.u8()?)?;
                    let first = stack.len().checked_sub(r.u8()? as usize)?;
                    let answer = self.call(func, &stack[first..]);
                    stack.truncate(first);
                    fold(answer)
                }
                _ => {
                    let b = self.one(stack.pop()?);
                    let a = self.one(stack.pop()?);
                    fold(binary(code, a, b))
                }
            };
            stack.push(operand);
        }
        let last = stack.pop()?;
        stack.is_empty().then(|| self.one(last))
    }

    fn slot(&self, slot: u16) -> Value<'a> {
        if slot == EMPTY_SLOT {
            return Value::Empty;
        }
        self.values
            .get(slot as usize)
            .copied()
            .unwrap_or(Value::Fault(Fault::Ref))
    }

    fn at(&self, range: Range, index: usize) -> Value<'a> {
        match range.slots.get(index * 2..index * 2 + 2) {
            Some(b) => self.slot(u16::from_be_bytes([b[0], b[1]])),
            None => Value::Fault(Fault::Ref),
        }
    }

    fn cells(&self, range: Range<'a>) -> impl Iterator<Item = Value<'a>> + '_ {
        (0..range.rows * range.cols).map(move |i| self.at(range, i))
    }

    /// A single value; a range of one cell counts as that cell.
    fn one(&self, operand: Operand<'a>) -> Value<'a> {
        match operand {
            Operand::One(value) => value,
            Operand::Missing => Value::Empty,
            Operand::Range(r) if r.rows * r.cols == 1 => self.at(r, 0),
            Operand::Range(_) => Value::Fault(Fault::Value),
        }
    }

    /// Visits the numbers in the arguments. As in Excel, text and logical
    /// values count when typed into the formula and are skipped inside ranges.
    fn numbers(
        &self,
        args: &[Operand<'a>],
        mut each: impl FnMut(i128) -> Option<()>,
    ) -> Result<(), Fault> {
        for arg in args {
            match *arg {
                Operand::Range(range) => {
                    for value in self.cells(range) {
                        match value {
                            Value::Num(n) => each(n).ok_or(Fault::Num)?,
                            Value::Fault(f) => return Err(f),
                            _ => {}
                        }
                    }
                }
                Operand::Missing => each(0).ok_or(Fault::Num)?,
                Operand::One(Value::Empty) => {}
                Operand::One(value) => each(value.number()?).ok_or(Fault::Num)?,
            }
        }
        Ok(())
    }

    fn sorted(&self, args: &[Operand<'a>]) -> Result<Vec<i128>, Fault> {
        let mut all = Vec::new();
        self.numbers(args, |n| {
            all.push(n);
            Some(())
        })?;
        all.sort_unstable();
        Ok(all)
    }

    fn call(&self, func: Func, args: &[Operand<'a>]) -> Answer<'a> {
        let arg = |i: usize| args.get(i).map_or(Value::Empty, |a| self.one(*a));
        let number = |i: usize| arg(i).number();
        let whole = |i: usize| {
            let n = num::round_to(number(i)?, num::ONE, Rounding::Down).ok_or(Fault::Num)?;
            i64::try_from(n / num::ONE).map_err(|_| Fault::Num)
        };
        let day = |i: usize| {
            let n = num::round_to(number(i)?, num::ONE, Rounding::Floor).ok_or(Fault::Num)?;
            match i64::try_from(n / num::ONE) {
                Ok(n @ 0..=2_958_465) => Ok(n),
                _ => Err(Fault::Num),
            }
        };
        let digits = |i: usize| i32::try_from(whole(i)?).map_err(|_| Fault::Num);
        let given = |i: usize| args.get(i).is_some_and(|a| !matches!(a, Operand::Missing));
        let range = |i: usize| match args.get(i) {
            Some(Operand::Range(r)) => Ok(*r),
            _ => Err(Fault::Value),
        };
        let num_or = |n: Option<i128>| n.map(Value::Num).ok_or(Fault::Num);
        let int = |n: i64| Ok(Value::Num(num::from_int(n)));

        match func {
            Func::Sum => {
                let mut total = 0;
                self.numbers(args, |n| {
                    total = num::add(total, n)?;
                    Some(())
                })?;
                Ok(Value::Num(total))
            }
            Func::Min | Func::Max => {
                let mut best: Option<i128> = None;
                self.numbers(args, |n| {
                    best = Some(match best {
                        None => n,
                        Some(b) if func == Func::Min => b.min(n),
                        Some(b) => b.max(n),
                    });
                    Some(())
                })?;
                Ok(Value::Num(best.unwrap_or(0)))
            }
            Func::Average => {
                let (mut total, mut count) = (0, 0);
                self.numbers(args, |n| {
                    total = num::add(total, n)?;
                    count += 1;
                    Some(())
                })?;
                match count {
                    0 => Err(Fault::Div0),
                    _ => num_or(num::mul_div(total, 1, count)),
                }
            }
            Func::Product => {
                let mut total = None;
                self.numbers(args, |n| {
                    total = Some(num::mul(total.unwrap_or(num::ONE), n)?);
                    Some(())
                })?;
                Ok(Value::Num(total.unwrap_or(0)))
            }
            Func::Median => {
                let all = self.sorted(args)?;
                let mid = all.len() / 2;
                match all.len() {
                    0 => Err(Fault::Num),
                    n if n % 2 == 1 => Ok(Value::Num(all[mid])),
                    _ => num_or(num::add(all[mid - 1], all[mid]).and_then(|s| num::mul_div(s, 1, 2))),
                }
            }
            Func::Large | Func::Small => {
                let all = self.sorted(&args[..1])?;
                let k = usize::try_from(whole(1)?).map_err(|_| Fault::Num)?;
                if k == 0 || k > all.len() {
                    return Err(Fault::Num);
                }
                let i = if func == Func::Small { k - 1 } else { all.len() - k };
                Ok(Value::Num(all[i]))
            }
            Func::Count | Func::CountA => {
                let counts = |v: Value, typed: bool| match v {
                    Value::Empty => false,
                    _ if func == Func::CountA => true,
                    Value::Num(_) => true,
                    Value::Fault(_) => false,
                    v => typed && v.number().is_ok(),
                };
                let mut n = 0;
                for a in args {
                    match *a {
                        Operand::Range(r) => {
                            n += self.cells(r).filter(|v| counts(*v, false)).count() as i64
                        }
                        Operand::One(v) => n += counts(v, true) as i64,
                        Operand::Missing => n += 1,
                    }
                }
                int(n)
            }
            Func::SumProduct => {
                let (rows, cols) = range(0).map(|r| (r.rows, r.cols))?;
                let mut total = 0;
                for i in 0..rows * cols {
                    let mut product = num::ONE;
                    for a in 0..args.len() {
                        let r = range(a)?;
                        if (r.rows, r.cols) != (rows, cols) {
                            return Err(Fault::Value);
                        }
                        let n = match self.at(r, i) {
                            Value::Num(n) => n,
                            Value::Fault(f) => return Err(f),
                            _ => 0,
                        };
                        product = num::mul(product, n).ok_or(Fault::Num)?;
                    }
                    total = num::add(total, product).ok_or(Fault::Num)?;
                }
                Ok(Value::Num(total))
            }
            Func::SumIf | Func::CountIf => {
                let test = range(0)?;
                let condition = Condition::new(arg(1))?;
                let sum = if given(2) { range(2)? } else { test };
                if (sum.rows, sum.cols) != (test.rows, test.cols) {
                    return Err(Fault::Value);
                }
                let (mut total, mut count) = (0, 0);
                for (i, value) in self.cells(test).enumerate() {
                    if !condition.accepts(value) {
                        continue;
                    }
                    count += 1;
                    if func == Func::SumIf {
                        match self.at(sum, i) {
                            Value::Num(n) => total = num::add(total, n).ok_or(Fault::Num)?,
                            Value::Fault(f) => return Err(f),
                            _ => {}
                        }
                    }
                }
                if func == Func::CountIf {
                    int(count)
                } else {
                    Ok(Value::Num(total))
                }
            }

            Func::If => {
                if arg(0).truth()? {
                    Ok(arg(1))
                } else if args.len() < 3 {
                    Ok(Value::Bool(false))
                } else {
                    Ok(arg(2))
                }
            }
            Func::Ifs => {
                if args.len() % 2 == 1 {
                    return Err(Fault::NA);
                }
                for i in (0..args.len()).step_by(2) {
                    if arg(i).truth()? {
                        return Ok(arg(i + 1));
                    }
                }
                Err(Fault::NA)
            }
            Func::IfError => Ok(match arg(0) {
                Value::Fault(_) => arg(1),
                value => value,
            }),
            Func::And | Func::Or => {
                let mut result = func == Func::And;
                let mut any = false;
                let mut take = |b: bool| {
                    any = true;
                    result = if func == Func::And { result && b } else { result || b };
                };
                for a in args {
                    match *a {
                        Operand::Range(r) => {
                            for v in self.cells(r) {
                                match v {
                                    Value::Empty | Value::Text(_) => {}
                                    v => take(v.truth()?),
                                }
                            }
                        }
                        Operand::One(Value::Empty) => {}
                        _ => take(self.one(*a).truth()?),
                    }
                }
                if any {
                    Ok(Value::Bool(result))
                } else {
                    Err(Fault::Value)
                }
            }
            Func::Not => arg(0).truth().map(|b| Value::Bool(!b)),
            Func::Choose => match usize::try_from(whole(0)?) {
                Ok(i) if i >= 1 && i < args.len() => Ok(arg(i)),
                _ => Err(Fault::Value),
            },

            Func::Abs => num_or(number(0)?.checked_abs()),
            Func::Sign => int(number(0)?.signum() as i64),
            Func::Int => num_or(num::round_to(number(0)?, num::ONE, Rounding::Floor)),
            Func::Round => num_or(num::round_digits(number(0)?, digits(1)?, Rounding::Nearest)),
            Func::RoundUp => num_or(num::round_digits(number(0)?, digits(1)?, Rounding::Up)),
            Func::RoundDown => num_or(num::round_digits(number(0)?, digits(1)?, Rounding::Down)),
            Func::Trunc => {
                let places = if given(1) { digits(1)? } else { 0 };
                num_or(num::round_digits(number(0)?, places, Rounding::Down))
            }
            Func::Ceiling | Func::Floor => {
                let (n, unit) = (number(0)?, number(1)?);
                let up = func == Func::Ceiling;
                if n == 0 || (unit == 0 && up) {
                    return Ok(Value::Num(0));
                }
                if unit == 0 {
                    return Err(Fault::Div0);
                }
                if n > 0 && unit < 0 {
                    return Err(Fault::Num);
                }
                // With both negative Excel mirrors the positive answer.
                let mirrored = unit < 0;
                let n = if mirrored { -n } else { n };
                let steps = if up { -n } else { n };
                let r = num::round_to(steps, unit.abs(), Rounding::Floor).ok_or(Fault::Num)?;
                Ok(Value::Num(if up != mirrored { -r } else { r }))
            }
            Func::MRound => {
                let (n, unit) = (number(0)?, number(1)?);
                if n == 0 || unit == 0 {
                    return Ok(Value::Num(0));
                }
                if (n < 0) != (unit < 0) {
                    return Err(Fault::Num);
                }
                num_or(num::round_to(n, unit.abs(), Rounding::Nearest))
            }
            Func::Mod => {
                let (n, d) = (number(0)?, number(1)?);
                if d == 0 {
                    return Err(Fault::Div0);
                }
                let mut r = n % d;
                if r != 0 && (r < 0) != (d < 0) {
                    r += d;
                }
                let dust = r.abs() < num::EPSILON || (d - r).abs() < num::EPSILON;
                Ok(Value::Num(if dust { 0 } else { r }))
            }
            Func::Power => binary(op::POW, arg(0), arg(1)),
            Func::Sqrt => num_or(num::sqrt(number(0)?)),
            Func::Exp => num_or(num::exp(number(0)?)),
            Func::Ln => num_or(num::ln(number(0)?)),
            Func::Pmt => {
                let opt = |i| if given(i) { number(i) } else { Ok(0) };
                let answer = payment(number(0)?, number(1)?, number(2)?, opt(3)?, opt(4)? != 0);
                num_or(answer)
            }

            Func::VLookup | Func::HLookup => {
                let table = range(1)?;
                let find = if given(3) && !arg(3).truth()? {
                    Find::Exact
                } else {
                    Find::AtMost
                };
                let down = func == Func::VLookup;
                let (length, width) = if down {
                    (table.rows, table.cols)
                } else {
                    (table.cols, table.rows)
                };
                let index = |along: usize, across: usize| {
                    if down {
                        along * table.cols + across
                    } else {
                        across * table.cols + along
                    }
                };
                let across = match usize::try_from(whole(2)?) {
                    Ok(n) if n >= 1 && n <= width => n - 1,
                    Ok(n) if n > width => return Err(Fault::Ref),
                    _ => return Err(Fault::Value),
                };
                let keys = (0..length).map(|i| self.at(table, index(i, 0)));
                let row = position(arg(0), keys, find)?;
                Ok(self.at(table, index(row, across)))
            }
            Func::XLookup => {
                let (keys, results) = (range(1)?, range(2)?);
                let length = keys.rows * keys.cols;
                if (keys.rows != 1 && keys.cols != 1) || results.rows * results.cols != length {
                    return Err(Fault::Value);
                }
                let find = match if given(4) { whole(4)? } else { 0 } {
                    0 => Find::Exact,
                    -1 => Find::AtMost,
                    1 => Find::AtLeast,
                    _ => return Err(Fault::Value),
                };
                match position(arg(0), self.cells(keys), find) {
                    Ok(i) => Ok(self.at(results, i)),
                    Err(Fault::NA) if given(3) => Ok(arg(3)),
                    Err(f) => Err(f),
                }
            }
            Func::Lookup => {
                let keys = range(1)?;
                let results = if given(2) { range(2)? } else { keys };
                if keys.rows != 1 && keys.cols != 1 {
                    return Err(Fault::Value);
                }
                let i = position(arg(0), self.cells(keys), Find::AtMost)?;
                Ok(self.at(results, i))
            }
            Func::Match => {
                let keys = range(1)?;
                if keys.rows != 1 && keys.cols != 1 {
                    return Err(Fault::NA);
                }
                let find = match if given(2) { number(2)? } else { num::ONE } {
                    0 => Find::Exact,
                    n if n > 0 => Find::AtMost,
                    _ => Find::AtLeast,
                };
                int(position(arg(0), self.cells(keys), find)? as i64 + 1)
            }
            Func::Index => {
                let table = range(0)?;
                let (mut row, mut col) = (whole(1)?, if given(2) { whole(2)? } else { 1 });
                if table.rows == 1 && !given(2) {
                    (row, col) = (1, row);
                }
                match (usize::try_from(row), usize::try_from(col)) {
                    (Ok(0), _) | (_, Ok(0)) => Err(Fault::Value),
                    (Ok(r), Ok(c)) if r <= table.rows && c <= table.cols => {
                        Ok(self.at(table, (r - 1) * table.cols + c - 1))
                    }
                    (Ok(_), Ok(_)) => Err(Fault::Ref),
                    _ => Err(Fault::Value),
                }
            }

            Func::Date => {
                let (y, m, d) = (whole(0)?, whole(1)?, whole(2)?);
                let y = if (0..1900).contains(&y) { y + 1900 } else { y };
                if !(1900..=9999).contains(&y) || m.abs() > 120_000 || d.abs() > 4_000_000 {
                    return Err(Fault::Num);
                }
                match date::from_civil(y, m, d) {
                    serial @ 0..=2_958_465 => int(serial),
                    _ => Err(Fault::Num),
                }
            }
            Func::Year => int(date::to_civil(day(0)?).0),
            Func::Month => int(date::to_civil(day(0)?).1),
            Func::Day => int(date::to_civil(day(0)?).2),
            Func::Days => int(day(0)? - day(1)?),
            Func::EDate | Func::EoMonth => {
                let (start, months) = (day(0)?, whole(1)?);
                if months.abs() > 120_000 {
                    return Err(Fault::Num);
                }
                let serial = if func == Func::EDate {
                    date::add_months(start, months)
                } else {
                    date::end_of_month(start, months)
                };
                match serial {
                    0..=2_958_465 => int(serial),
                    _ => Err(Fault::Num),
                }
            }
            Func::DatedIf => {
                let (start, end) = (day(0)?, day(1)?);
                let Value::Text(unit) = arg(2) else {
                    return Err(Fault::Num);
                };
                if start > end {
                    return Err(Fault::Num);
                }
                let months = date::months_between(start, end);
                int(match unit.to_ascii_uppercase().as_str() {
                    "D" => end - start,
                    "M" => months,
                    "Y" => months / 12,
                    "YM" => months % 12,
                    "MD" => end - date::add_months(start, months),
                    "YD" => end - date::add_months(start, months / 12 * 12),
                    _ => return Err(Fault::Num),
                })
            }
            Func::Now => Ok(Value::Num(date::from_unix(self.now))),
            Func::Today => num_or(num::round_to(
                date::from_unix(self.now),
                num::ONE,
                Rounding::Floor,
            )),
        }
    }
}

fn fold(answer: Answer) -> Operand {
    Operand::One(answer.unwrap_or_else(Value::Fault))
}

fn binary<'a>(code: u8, a: Value<'a>, b: Value<'a>) -> Answer<'a> {
    if (op::EQ..=op::GE).contains(&code) {
        let order = compare(a, b)?;
        return Ok(Value::Bool(match code {
            op::EQ => order == Ordering::Equal,
            op::NE => order != Ordering::Equal,
            op::LT => order == Ordering::Less,
            op::LE => order != Ordering::Greater,
            op::GT => order == Ordering::Greater,
            _ => order != Ordering::Less,
        }));
    }
    let (a, b) = (a.number()?, b.number()?);
    let answer = match code {
        op::ADD => num::add(a, b),
        op::SUB => num::sub(a, b),
        op::MUL => num::mul(a, b),
        op::DIV if b == 0 => return Err(Fault::Div0),
        op::DIV => num::div(a, b),
        op::POW if a == 0 && b < 0 => return Err(Fault::Div0),
        op::POW => num::pow(a, b),
        _ => return Err(Fault::Ref),
    };
    answer.map(Value::Num).ok_or(Fault::Num)
}

/// Excel's `PMT`: the level payment that clears a loan.
fn payment(rate: i128, periods: i128, present: i128, future: i128, early: bool) -> Option<i128> {
    if rate == 0 {
        return num::div(-num::add(present, future)?, periods);
    }
    let growth = num::pow(num::add(num::ONE, rate)?, periods)?;
    let owed = num::add(num::mul(present, growth)?, future)?;
    let factor = num::div(num::sub(growth, num::ONE)?, rate)?;
    let factor = if early {
        num::mul(factor, num::add(num::ONE, rate)?)?
    } else {
        factor
    };
    num::div(-owed, factor)
}
