//! What each function does.

use crate::compile::op;
use crate::date;
use crate::func::Func;
use crate::lookup::{position, Condition, Find};
use crate::num::{self, Rounding};
use crate::operand::{Array, Cells, Operand};
use crate::value::{compare, Fault, Value};
use alloc::vec::Vec;
use core::cmp::Ordering;

type Answer<'a> = Result<Value<'a>, Fault>;

/// The last day Excel knows, 31 December 9999.
const LAST_DAY: i64 = 2_958_465;

/// Runs a function on its arguments. The compiler has checked their number.
pub fn call<'a>(
    cells: &Cells<'_, 'a>,
    now: u64,
    func: Func,
    args: &[Operand<'a>],
) -> Result<Operand<'a>, Fault> {
    let one = |i: usize| args.get(i).map_or(Value::Empty, |a| cells.one(a));
    let table = match func {
        Func::Index => Some(&args[0]),
        Func::Match | Func::Lookup | Func::XLookup | Func::VLookup | Func::HLookup => {
            Some(&args[1])
        }
        _ => None,
    };
    if let Some(Operand::One(Value::Fault(f))) = table {
        return Err(*f);
    }
    match func {
        Func::Sum | Func::Average | Func::Min | Func::Max | Func::Product => {
            total(cells, func, args).map(Into::into)
        }
        Func::Median => {
            let all = sorted(cells, args)?;
            let mid = all.len() / 2;
            let middle = match all.len() {
                0 => None,
                n if n % 2 == 1 => Some(all[mid]),
                _ => num::add(all[mid - 1], all[mid]).and_then(|s| num::mul_div(s, 1, 2)),
            };
            number_or(middle).map(Into::into)
        }
        Func::Large | Func::Small => {
            let all = sorted(cells, &args[..1])?;
            let k = usize::try_from(whole(one(1))?).map_err(|_| Fault::Num)?;
            if k == 0 || k > all.len() {
                return Err(Fault::Num);
            }
            let i = if func == Func::Small {
                k - 1
            } else {
                all.len() - k
            };
            Ok(Value::Num(all[i]).into())
        }
        Func::Rank => {
            let wanted = one(0).number()?;
            let rising = one(2).number()? != 0;
            let (mut ahead, mut found) = (0, false);
            numbers(cells, &args[1..2], |n| {
                match num::cmp(n, wanted) {
                    Ordering::Equal => found = true,
                    Ordering::Less => ahead += rising as i64,
                    Ordering::Greater => ahead += !rising as i64,
                }
                Some(())
            })?;
            if found {
                integer(ahead + 1).map(Into::into)
            } else {
                Err(Fault::NA)
            }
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
                let typed = !a.is_block();
                n += cells.items(a).filter(|v| counts(*v, typed)).count() as i64;
                n += matches!(a, Operand::Missing) as i64;
            }
            integer(n).map(Into::into)
        }
        Func::SumProduct => {
            let shape = args[0].shape();
            if args.iter().any(|a| a.shape() != shape) {
                return Err(Fault::Value);
            }
            let mut sum = 0;
            for i in 0..shape.0 * shape.1 {
                let mut product = num::ONE;
                for a in args {
                    let n = match cells.item(a, i) {
                        Value::Num(n) => n,
                        Value::Fault(f) => return Err(f),
                        _ => 0,
                    };
                    product = num::mul(product, n).ok_or(Fault::Num)?;
                }
                sum = num::add(sum, product).ok_or(Fault::Num)?;
            }
            Ok(Value::Num(sum).into())
        }

        Func::CountIf => Ok(cells.lift(&args[1..2], |v| {
            gather(cells, func, &args[0], &[(&args[0], v[0])])
        })),
        Func::SumIf | Func::AverageIf => {
            let from = args.get(2).unwrap_or(&args[0]);
            Ok(cells.lift(&args[1..2], |v| {
                gather(cells, func, from, &[(&args[0], v[0])])
            }))
        }
        Func::CountIfs | Func::SumIfs | Func::AverageIfs | Func::MinIfs | Func::MaxIfs => {
            let pairs = if func == Func::CountIfs {
                args
            } else {
                &args[1..]
            };
            if pairs.len() % 2 == 1 {
                return Err(Fault::Value);
            }
            // Conditions may be arrays, as in SUM(SUMIFS(…,{"a","b"})).
            let wanted: Vec<Operand> = pairs.iter().skip(1).step_by(2).cloned().collect();
            Ok(cells.lift(&wanted, |v| {
                let tests = pairs.iter().step_by(2).zip(v.iter().copied());
                gather(cells, func, &args[0], &tests.collect::<Vec<_>>())
            }))
        }

        Func::And | Func::Or => {
            let (mut all, mut any, mut seen) = (true, false, false);
            for a in args {
                for v in cells.items(a) {
                    if v.is_empty() || (a.is_block() && matches!(v, Value::Text(_))) {
                        continue;
                    }
                    let b = v.truth()?;
                    (all, any, seen) = (all && b, any || b, true);
                }
            }
            match seen {
                true => Ok(Value::Bool(if func == Func::And { all } else { any }).into()),
                false => Err(Fault::Value),
            }
        }

        Func::VLookup | Func::HLookup => {
            let exact = args.len() > 3 && !one(3).truth()?;
            let find = if exact { Find::Exact } else { Find::Rising };
            let table = &args[1];
            let (rows, cols) = table.shape();
            let down = func == Func::VLookup;
            let (length, width) = if down { (rows, cols) } else { (cols, rows) };
            let across = match usize::try_from(whole(one(2))?) {
                Ok(n) if n > width => return Err(Fault::Ref),
                Ok(n) if n >= 1 => n - 1,
                _ => return Err(Fault::Value),
            };
            let at = |along: usize, across: usize| match down {
                true => cells.item(table, along * cols + across),
                false => cells.item(table, across * cols + along),
            };
            Ok(cells.lift(&args[..1], |v| {
                let found = position(v[0], (0..length).map(|i| at(i, 0)), find)?;
                Ok(at(found, across))
            }))
        }
        Func::XLookup => {
            let (keys, results) = (&args[1], &args[2]);
            let (rows, cols) = keys.shape();
            if (rows != 1 && cols != 1) || results.shape() != (rows, cols) {
                return Err(Fault::Value);
            }
            let find = match whole(one(4))? {
                0 => Find::Exact,
                -1 => Find::AtMost,
                1 => Find::AtLeast,
                _ => return Err(Fault::Value),
            };
            let backwards = match args.get(5).map(|_| whole(one(5))) {
                None | Some(Ok(1)) => false,
                Some(Ok(-1)) => true,
                _ => return Err(Fault::Value),
            };
            let last = rows * cols - 1;
            Ok(cells.lift(&args[..1], |v| {
                let place = |i| if backwards { last - i } else { i };
                match position(v[0], (0..=last).map(|i| cells.item(keys, place(i))), find) {
                    Ok(i) => Ok(cells.item(results, place(i))),
                    Err(Fault::NA) if args.len() > 3 && !matches!(args[3], Operand::Missing) => {
                        Ok(one(3))
                    }
                    Err(f) => Err(f),
                }
            }))
        }
        Func::Lookup => {
            let keys = &args[1];
            let results = args.get(2).unwrap_or(keys);
            let (rows, cols) = keys.shape();
            if rows != 1 && cols != 1 {
                return Err(Fault::Value);
            }
            Ok(cells.lift(&args[..1], |v| {
                let i = position(v[0], cells.items(keys), Find::Rising)?;
                Ok(cells.item(results, i))
            }))
        }
        Func::Match => {
            let keys = &args[1];
            let (rows, cols) = keys.shape();
            if rows != 1 && cols != 1 {
                return Err(Fault::NA);
            }
            let find = match if args.len() > 2 {
                one(2).number()?
            } else {
                num::ONE
            } {
                0 => Find::Exact,
                n if n > 0 => Find::Rising,
                _ => Find::Falling,
            };
            Ok(cells.lift(&args[..1], |v| {
                integer(position(v[0], cells.items(keys), find)? as i64 + 1)
            }))
        }
        Func::Index => index(cells, args),

        _ => Ok(cells.lift(args, |v| scalar(func, v, now))),
    }
}

/// Visits the numbers in the arguments. As in Excel, text and logical values
/// count when typed into the formula and are skipped inside ranges.
fn numbers<'a>(
    cells: &Cells<'_, 'a>,
    args: &[Operand<'a>],
    mut each: impl FnMut(i128) -> Option<()>,
) -> Result<(), Fault> {
    for arg in args {
        for value in cells.items(arg) {
            let n = match value {
                Value::Num(n) => n,
                Value::Fault(f) => return Err(f),
                _ if arg.is_block() => continue,
                Value::Empty if !matches!(arg, Operand::Missing) => continue,
                typed => typed.number()?,
            };
            each(n).ok_or(Fault::Num)?;
        }
    }
    Ok(())
}

fn sorted<'a>(cells: &Cells<'_, 'a>, args: &[Operand<'a>]) -> Result<Vec<i128>, Fault> {
    let mut all = Vec::new();
    numbers(cells, args, |n| {
        all.push(n);
        Some(())
    })?;
    all.sort_unstable();
    Ok(all)
}

/// A running total, product or extreme.
#[derive(Default)]
struct Tally {
    result: i128,
    count: i128,
}

impl Tally {
    fn add(&mut self, func: Func, n: i128) -> Option<()> {
        self.result = match func {
            _ if self.count == 0 => n,
            Func::Min | Func::MinIfs => self.result.min(n),
            Func::Max | Func::MaxIfs => self.result.max(n),
            Func::Product => num::mul(self.result, n)?,
            _ => num::add(self.result, n)?,
        };
        self.count += 1;
        Some(())
    }

    fn finish<'a>(self, func: Func) -> Answer<'a> {
        match func {
            Func::CountIf | Func::CountIfs => integer(self.count as i64),
            Func::Average | Func::AverageIf | Func::AverageIfs => match self.count {
                0 => Err(Fault::Div0),
                n => number_or(num::mul_div(self.result, 1, n)),
            },
            _ => Ok(Value::Num(self.result)),
        }
    }
}

fn total<'a>(cells: &Cells<'_, 'a>, func: Func, args: &[Operand<'a>]) -> Answer<'a> {
    let mut tally = Tally::default();
    numbers(cells, args, |n| tally.add(func, n))?;
    tally.finish(func)
}

/// The `…IF` and `…IFS` functions: tallies `from` where every test holds.
fn gather<'a>(
    cells: &Cells<'_, 'a>,
    func: Func,
    from: &Operand<'a>,
    tests: &[(&Operand<'a>, Value<'a>)],
) -> Answer<'a> {
    let shape = tests[0].0.shape();
    let counting = matches!(func, Func::CountIf | Func::CountIfs);
    let odd = |a: &Operand| a.shape() != shape;
    if tests.iter().any(|(a, _)| odd(a)) || (!counting && odd(from)) {
        return Err(Fault::Value);
    }
    let mut conditions = Vec::with_capacity(tests.len());
    for (range, wanted) in tests {
        conditions.push((*range, Condition::new(*wanted)?));
    }
    let mut tally = Tally::default();
    for i in 0..shape.0 * shape.1 {
        if !conditions.iter().all(|(a, c)| c.accepts(cells.item(a, i))) {
            continue;
        }
        if counting {
            tally.count += 1;
            continue;
        }
        match cells.item(from, i) {
            Value::Num(n) => tally.add(func, n).ok_or(Fault::Num)?,
            Value::Fault(f) => return Err(f),
            _ => {}
        }
    }
    tally.finish(func)
}

/// `INDEX`; a row or column of 0 takes the whole of it.
fn index<'a>(cells: &Cells<'_, 'a>, args: &[Operand<'a>]) -> Result<Operand<'a>, Fault> {
    let table = &args[0];
    let (rows, cols) = table.shape();
    let size = |i: usize| {
        let n = whole(cells.one(&args[i]))?;
        usize::try_from(n).map_err(|_| Fault::Value)
    };
    let (row, col) = match args.len() {
        2 if rows == 1 => (1, size(1)?),
        2 if cols == 1 => (size(1)?, 1),
        2 => (size(1)?, 0),
        _ => (size(1)?, size(2)?),
    };
    if row > rows || col > cols {
        return Err(Fault::Ref);
    }
    let span = |n: usize, all: usize| if n == 0 { 0..all } else { n - 1..n };
    let (down, across) = (span(row, rows), span(col, cols));
    if down.len() * across.len() == 1 {
        return Ok(cells.item(table, down.start * cols + across.start).into());
    }
    let mut values = Vec::with_capacity(down.len() * across.len());
    for r in down.clone() {
        values.extend(across.clone().map(|c| cells.item(table, r * cols + c)));
    }
    Ok(Operand::Array(Array {
        rows: down.len(),
        cols: across.len(),
        values,
    }))
}

/// Functions that turn single values into a single value.
fn scalar<'a>(func: Func, v: &[Value<'a>], now: u64) -> Answer<'a> {
    let arg = |i: usize| v.get(i).copied().unwrap_or(Value::Empty);
    let number = |i: usize| arg(i).number();
    let digits = |i: usize| i32::try_from(whole(arg(i))?).map_err(|_| Fault::Num);
    let round = |digits: i32, mode| number_or(num::round_digits(number(0)?, digits, mode));

    match func {
        Func::If => match (arg(0).truth()?, v.len()) {
            (true, _) => Ok(arg(1)),
            (false, 2) => Ok(Value::Bool(false)),
            (false, _) => Ok(arg(2)),
        },
        Func::Ifs => {
            for [test, answer] in v.as_chunks().0 {
                if test.truth()? {
                    return Ok(*answer);
                }
            }
            Err(Fault::NA)
        }
        Func::Switch => {
            let (cases, rest) = v[1..].as_chunks::<2>();
            for [case, answer] in cases {
                if compare(v[0], *case)? == Ordering::Equal {
                    return Ok(*answer);
                }
            }
            rest.first().copied().ok_or(Fault::NA)
        }
        Func::IfError => Ok(match arg(0) {
            Value::Fault(_) => arg(1),
            value => value,
        }),
        Func::IfNa => Ok(match arg(0) {
            Value::Fault(Fault::NA) => arg(1),
            value => value,
        }),
        Func::Not => arg(0).truth().map(|b| Value::Bool(!b)),
        Func::Choose => match usize::try_from(whole(arg(0))?) {
            Ok(i) if i >= 1 && i < v.len() => Ok(arg(i)),
            _ => Err(Fault::Value),
        },
        Func::IsBlank => Ok(Value::Bool(arg(0).is_empty())),
        Func::IsNumber => Ok(Value::Bool(matches!(arg(0), Value::Num(_)))),
        Func::IsText => Ok(Value::Bool(matches!(arg(0), Value::Text(_)))),
        Func::IsError => Ok(Value::Bool(matches!(arg(0), Value::Fault(_)))),
        Func::IsNa => Ok(Value::Bool(arg(0) == Value::Fault(Fault::NA))),

        Func::Abs => number_or(number(0)?.checked_abs()),
        Func::Sign => integer(number(0)?.signum() as i64),
        Func::Int => round(0, Rounding::Floor),
        Func::Round => round(digits(1)?, Rounding::Nearest),
        Func::RoundUp => round(digits(1)?, Rounding::Up),
        Func::RoundDown | Func::Trunc => round(digits(1)?, Rounding::Down),
        Func::Ceiling | Func::Floor => to_multiple(number(0)?, number(1)?, func == Func::Ceiling),
        Func::MRound => {
            let (n, unit) = (number(0)?, number(1)?);
            if n == 0 || unit == 0 {
                return Ok(Value::Num(0));
            }
            if (n < 0) != (unit < 0) {
                return Err(Fault::Num);
            }
            number_or(num::round_to(n, unit.abs(), Rounding::Nearest))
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
        Func::Sqrt => number_or(num::sqrt(number(0)?)),
        Func::Exp => number_or(num::exp(number(0)?)),
        Func::Ln => number_or(num::ln(number(0)?)),
        Func::Pmt => number_or(payment(
            number(0)?,
            number(1)?,
            number(2)?,
            number(3)?,
            number(4)? != 0,
        )),

        Func::Date => {
            let (y, m, d) = (whole(arg(0))?, whole(arg(1))?, whole(arg(2))?);
            let y = if (0..1900).contains(&y) { y + 1900 } else { y };
            if !(1900..=9999).contains(&y) || m.abs() > 120_000 || d.abs() > LAST_DAY {
                return Err(Fault::Num);
            }
            day_number(date::from_civil(y, m, d))
        }
        Func::Year => integer(date::to_civil(day(arg(0))?).0),
        Func::Month => integer(date::to_civil(day(arg(0))?).1),
        Func::Day => integer(date::to_civil(day(arg(0))?).2),
        Func::Days => integer(day(arg(0))? - day(arg(1))?),
        Func::Weekday => {
            // Day 1, 31 December 1899, was a Sunday.
            let sunday0 = (day(arg(0))? + 6) % 7;
            let first = match if v.len() > 1 { whole(arg(1))? } else { 1 } {
                1 => 0,
                2 => 1,
                3 => return integer((sunday0 + 6) % 7),
                // 11 starts the week on Monday, 12 on Tuesday, up to 17.
                n @ 11..=17 => n - 10,
                _ => return Err(Fault::Num),
            };
            integer((sunday0 - first).rem_euclid(7) + 1)
        }
        Func::EDate | Func::EoMonth => {
            let (start, months) = (day(arg(0))?, whole(arg(1))?);
            if months.abs() > 120_000 {
                return Err(Fault::Num);
            }
            day_number(if func == Func::EDate {
                date::add_months(start, months)
            } else {
                date::end_of_month(start, months)
            })
        }
        Func::DatedIf => {
            let (start, end) = (day(arg(0))?, day(arg(1))?);
            let Value::Text(unit) = arg(2) else {
                return Err(Fault::Num);
            };
            if start > end {
                return Err(Fault::Num);
            }
            let months = date::months_between(start, end);
            integer(match unit.to_ascii_uppercase().as_str() {
                "D" => end - start,
                "M" => months,
                "Y" => months / 12,
                "YM" => months % 12,
                "MD" => end - date::add_months(start, months),
                "YD" => end - date::add_months(start, months / 12 * 12),
                _ => return Err(Fault::Num),
            })
        }
        Func::Now => Ok(Value::Num(date::from_unix(now))),
        Func::Today => number_or(num::round_to(
            date::from_unix(now),
            num::ONE,
            Rounding::Floor,
        )),
        _ => Err(Fault::Value),
    }
}

/// The two-sided operators, from `+` to `>=`.
pub fn binary<'a>(code: u8, a: Value<'a>, b: Value<'a>) -> Answer<'a> {
    if code >= op::EQ {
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
    number_or(match code {
        op::ADD => num::add(a, b),
        op::SUB => num::sub(a, b),
        op::MUL => num::mul(a, b),
        op::DIV if b == 0 => return Err(Fault::Div0),
        op::DIV => num::div(a, b),
        op::POW if a == 0 && b < 0 => return Err(Fault::Div0),
        _ => num::pow(a, b),
    })
}

fn number_or<'a>(n: Option<i128>) -> Answer<'a> {
    n.map(Value::Num).ok_or(Fault::Num)
}

fn integer<'a>(n: i64) -> Answer<'a> {
    Ok(Value::Num(num::from_int(n)))
}

/// The whole part of a number.
fn whole(value: Value) -> Result<i64, Fault> {
    let n = num::round_to(value.number()?, num::ONE, Rounding::Down).ok_or(Fault::Num)?;
    i64::try_from(n / num::ONE).map_err(|_| Fault::Num)
}

/// The day a date-time falls on.
fn day(value: Value) -> Result<i64, Fault> {
    let n = num::round_to(value.number()?, num::ONE, Rounding::Floor).ok_or(Fault::Num)?;
    match i64::try_from(n / num::ONE) {
        Ok(n @ 0..=LAST_DAY) => Ok(n),
        _ => Err(Fault::Num),
    }
}

fn day_number<'a>(serial: i64) -> Answer<'a> {
    match serial {
        0..=LAST_DAY => integer(serial),
        _ => Err(Fault::Num),
    }
}

/// `CEILING` and `FLOOR`.
fn to_multiple<'a>(n: i128, unit: i128, up: bool) -> Answer<'a> {
    if n == 0 || (unit == 0 && up) {
        return Ok(Value::Num(0));
    }
    if unit == 0 {
        return Err(Fault::Div0);
    }
    if n > 0 && unit < 0 {
        return Err(Fault::Num);
    }
    // With both negative, Excel mirrors the answer for two positives.
    let mirrored = unit < 0;
    let n = if mirrored { -n } else { n };
    let steps = num::round_to(if up { -n } else { n }, unit.abs(), Rounding::Floor);
    let r = steps.ok_or(Fault::Num)?;
    Ok(Value::Num(if up != mirrored { -r } else { r }))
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
