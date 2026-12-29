//! Searching ranges: the `VLOOKUP` family, and `SUMIF` conditions.

use crate::compile::{read_literal, Literal};
use crate::value::{compare, Fault, Value};
use core::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Find {
    Exact,
    /// The largest value not above the wanted one, in ascending data.
    AtMost,
    /// The smallest value not below the wanted one, in descending data.
    AtLeast,
}

/// The index of the wanted value among `items`.
pub fn position<'a>(
    wanted: Value<'a>,
    items: impl Iterator<Item = Value<'a>>,
    find: Find,
) -> Result<usize, Fault> {
    if let Value::Fault(f) = wanted {
        return Err(f);
    }
    let mut best: Option<(usize, Value)> = None;
    for (i, item) in items.enumerate() {
        // Like Excel, skip cells of another kind.
        if core::mem::discriminant(&item) != core::mem::discriminant(&wanted) {
            continue;
        }
        let order = compare(item, wanted)?;
        if order == Ordering::Equal && find != Find::AtMost {
            return Ok(i);
        }
        let side = match find {
            Find::Exact => continue,
            Find::AtMost => Ordering::Less,
            Find::AtLeast => Ordering::Greater,
        };
        if order != side && order != Ordering::Equal {
            continue;
        }
        // Keep the nearest; on a tie the later one, as a binary search would.
        let nearer = match best {
            None => true,
            Some((_, held)) => {
                let o = compare(item, held)?;
                o == Ordering::Equal || (o == Ordering::Greater) == (find == Find::AtMost)
            }
        };
        if nearer {
            best = Some((i, item));
        }
    }
    best.map(|(i, _)| i).ok_or(Fault::NA)
}

/// A `SUMIF` condition such as `5`, `"North"`, `"N*"` or `">=10"`.
pub struct Condition<'a> {
    test: Test,
    wanted: Value<'a>,
}

#[derive(Clone, Copy, PartialEq)]
enum Test {
    Is,
    IsNot,
    Order(Ordering, bool),
}

impl<'a> Condition<'a> {
    pub fn new(value: Value<'a>) -> Result<Self, Fault> {
        let text = match value {
            Value::Fault(f) => return Err(f),
            Value::Text(t) => t,
            wanted => {
                return Ok(Condition {
                    test: Test::Is,
                    wanted,
                })
            }
        };
        const PREFIXES: [(&str, Test); 6] = [
            ("<>", Test::IsNot),
            ("<=", Test::Order(Ordering::Less, true)),
            (">=", Test::Order(Ordering::Greater, true)),
            ("<", Test::Order(Ordering::Less, false)),
            (">", Test::Order(Ordering::Greater, false)),
            ("=", Test::Is),
        ];
        let (test, rest) = PREFIXES
            .iter()
            .find_map(|(p, test)| text.strip_prefix(p).map(|rest| (*test, rest)))
            .unwrap_or((Test::Is, text));
        let wanted = match read_literal(rest) {
            Literal::Num(n) => Value::Num(n),
            Literal::Bool(b) => Value::Bool(b),
            _ if rest.is_empty() => Value::Empty,
            _ => Value::Text(rest),
        };
        Ok(Condition { test, wanted })
    }

    pub fn accepts(&self, value: Value) -> bool {
        match self.test {
            Test::Is => self.is(value),
            Test::IsNot => !self.is(value),
            Test::Order(side, or_equal) => {
                core::mem::discriminant(&value) == core::mem::discriminant(&self.wanted)
                    && compare(value, self.wanted)
                        .is_ok_and(|o| o == side || (or_equal && o == Ordering::Equal))
            }
        }
    }

    fn is(&self, value: Value) -> bool {
        match (value, self.wanted) {
            (Value::Text(t), Value::Text(pattern)) => matches_pattern(t, pattern),
            (Value::Text(t), Value::Empty) => t.is_empty(),
            (Value::Text(t), Value::Num(_)) => value
                .number()
                .is_ok_and(|n| !t.is_empty() && compare(Value::Num(n), self.wanted) == Ok(Ordering::Equal)),
            (Value::Empty, Value::Empty) => true,
            (Value::Empty, _) | (_, Value::Empty) => false,
            (value, wanted) => compare(value, wanted) == Ok(Ordering::Equal),
        }
    }
}

/// Matches `*` and `?`, without regard to case.
fn matches_pattern(text: &str, pattern: &str) -> bool {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let (mut t, mut p) = (text.chars(), pattern.chars());
    let mut retry: Option<(core::str::Chars, core::str::Chars)> = None;
    loop {
        let (before_t, before_p) = (t.clone(), p.clone());
        match (p.next(), t.next()) {
            (Some('*'), _) => {
                t = before_t;
                retry = Some((t.clone(), p.clone()));
            }
            (None, None) => return true,
            (Some('?'), Some(_)) => {}
            (Some(a), Some(b)) if lower(a) == lower(b) => {}
            _ => {
                let _ = before_p;
                let Some((rt, rp)) = &mut retry else {
                    return false;
                };
                if rt.next().is_none() {
                    return false;
                }
                t = rt.clone();
                p = rp.clone();
            }
        }
    }
}
