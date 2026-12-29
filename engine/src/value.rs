//! What a cell can hold, and how Excel turns one kind of value into another.

use crate::compile::{read_literal, Literal};
use crate::num;
use core::cmp::Ordering;

/// The errors a cell can show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Fault {
    Div0,
    Value,
    Ref,
    Num,
    NA,
}

impl Fault {
    pub const ALL: [Fault; 5] = [
        Fault::Div0,
        Fault::Value,
        Fault::Ref,
        Fault::Num,
        Fault::NA,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Fault::Div0 => "#DIV/0!",
            Fault::Value => "#VALUE!",
            Fault::Ref => "#REF!",
            Fault::Num => "#NUM!",
            Fault::NA => "#N/A",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value<'a> {
    Empty,
    Num(i128),
    Bool(bool),
    Text(&'a str),
    Fault(Fault),
}

impl<'a> Value<'a> {
    /// The number this value stands for in arithmetic.
    pub fn number(self) -> Result<i128, Fault> {
        match self {
            Value::Empty => Ok(0),
            Value::Num(n) => Ok(n),
            Value::Bool(b) => Ok(if b { num::ONE } else { 0 }),
            Value::Text(t) => match read_literal(t) {
                Literal::Num(n) => Ok(n),
                _ => Err(Fault::Value),
            },
            Value::Fault(f) => Err(f),
        }
    }

    pub fn truth(self) -> Result<bool, Fault> {
        match self {
            Value::Text(t) if t.eq_ignore_ascii_case("true") => Ok(true),
            Value::Text(t) if t.eq_ignore_ascii_case("false") => Ok(false),
            Value::Text(_) => Err(Fault::Value),
            other => other.number().map(|n| n != 0),
        }
    }

    pub fn is_empty(self) -> bool {
        matches!(self, Value::Empty)
    }
}

/// Excel's order: numbers, then text without regard to case, then FALSE, TRUE.
/// An empty cell takes the kind of whatever it is compared with.
pub fn compare(a: Value, b: Value) -> Result<Ordering, Fault> {
    use Value::*;
    let rank = |v: &Value| match v {
        Empty | Num(_) => 0,
        Text(_) => 1,
        Bool(_) => 2,
        Fault(_) => 3,
    };
    Ok(match (a, b) {
        (Fault(f), _) | (_, Fault(f)) => return Err(f),
        (Empty, Empty) => Ordering::Equal,
        (Num(x), Num(y)) => num::cmp(x, y),
        (Bool(x), Bool(y)) => x.cmp(&y),
        (Text(x), Text(y)) => compare_text(x, y),
        (Empty, Num(y)) => num::cmp(0, y),
        (Num(x), Empty) => num::cmp(x, 0),
        (Empty, Bool(y)) => false.cmp(&y),
        (Bool(x), Empty) => x.cmp(&false),
        (Empty, Text(y)) => compare_text("", y),
        (Text(x), Empty) => compare_text(x, ""),
        _ => rank(&a).cmp(&rank(&b)),
    })
}

fn compare_text(a: &str, b: &str) -> Ordering {
    let lower = |s| str::chars(s).flat_map(char::to_lowercase);
    lower(a).cmp(lower(b))
}
