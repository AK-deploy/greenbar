//! What functions work on: single values, ranges of cells, and arrays.

use crate::compile::{EMPTY_SLOT, MAX_RANGE};
use crate::value::{Fault, Value};
use alloc::vec::Vec;

#[derive(Clone)]
pub enum Operand<'a> {
    One(Value<'a>),
    Range(Range<'a>),
    Array(Array<'a>),
    /// An argument left out between two commas.
    Missing,
}

/// A block of cells, as slot numbers two bytes each.
#[derive(Clone, Copy)]
pub struct Range<'a> {
    pub rows: usize,
    pub cols: usize,
    pub slots: &'a [u8],
}

/// Values a formula made along the way.
#[derive(Clone)]
pub struct Array<'a> {
    pub rows: usize,
    pub cols: usize,
    pub values: Vec<Value<'a>>,
}

/// The cells worked out so far.
pub struct Cells<'m, 'a>(pub &'m [Value<'a>]);

impl<'a> Cells<'_, 'a> {
    fn slot(&self, slot: u16) -> Value<'a> {
        if slot == EMPTY_SLOT {
            return Value::Empty;
        }
        self.0
            .get(slot as usize)
            .copied()
            .unwrap_or(Value::Fault(Fault::Ref))
    }

    /// The value at `index`, counted along the rows.
    pub fn item(&self, operand: &Operand<'a>, index: usize) -> Value<'a> {
        let missing = Value::Fault(Fault::Ref);
        match operand {
            Operand::Missing => Value::Empty,
            Operand::One(value) => *value,
            Operand::Array(a) => a.values.get(index).copied().unwrap_or(missing),
            Operand::Range(r) => match r.slots.get(index * 2..index * 2 + 2) {
                Some(b) => self.slot(u16::from_be_bytes([b[0], b[1]])),
                None => missing,
            },
        }
    }

    pub fn items<'s>(&'s self, operand: &'s Operand<'a>) -> impl Iterator<Item = Value<'a>> + 's {
        let (rows, cols) = operand.shape();
        (0..rows * cols).map(move |i| self.item(operand, i))
    }

    /// A single value, or `#VALUE!` where many stand for one.
    pub fn one(&self, operand: &Operand<'a>) -> Value<'a> {
        match operand.shape() {
            (1, 1) => self.item(operand, 0),
            _ => Value::Fault(Fault::Value),
        }
    }

    /// Applies a function of single values across arrays, as Excel does:
    /// a lone value, row or column repeats to fill the largest shape.
    pub fn lift(
        &self,
        args: &[Operand<'a>],
        mut each: impl FnMut(&[Value<'a>]) -> Result<Value<'a>, Fault>,
    ) -> Operand<'a> {
        let (rows, cols) = args
            .iter()
            .map(Operand::shape)
            .fold((1, 1), |(r, c), (h, w)| (r.max(h), c.max(w)));
        let mut values = Vec::with_capacity(args.len());
        if (rows, cols) == (1, 1) {
            values.extend(args.iter().map(|a| self.item(a, 0)));
            return each(&values).unwrap_or_else(Value::Fault).into();
        }
        if rows * cols > MAX_RANGE {
            return Value::Fault(Fault::Num).into();
        }
        let mut out = Vec::with_capacity(rows * cols);
        for row in 0..rows {
            for col in 0..cols {
                values.clear();
                values.extend(args.iter().map(|a| {
                    let (h, w) = a.shape();
                    let (r, c) = (if h == 1 { 0 } else { row }, if w == 1 { 0 } else { col });
                    if r < h && c < w {
                        self.item(a, r * w + c)
                    } else {
                        Value::Fault(Fault::NA)
                    }
                }));
                out.push(each(&values).unwrap_or_else(Value::Fault));
            }
        }
        Operand::Array(Array {
            rows,
            cols,
            values: out,
        })
    }
}

impl<'a> Operand<'a> {
    pub fn shape(&self) -> (usize, usize) {
        match self {
            Operand::Range(r) => (r.rows, r.cols),
            Operand::Array(a) => (a.rows, a.cols),
            _ => (1, 1),
        }
    }

    /// Cells and arrays skip text when added up; typed values do not.
    pub fn is_block(&self) -> bool {
        matches!(self, Operand::Range(_) | Operand::Array(_))
    }
}

impl<'a> From<Value<'a>> for Operand<'a> {
    fn from(value: Value<'a>) -> Self {
        Operand::One(value)
    }
}
