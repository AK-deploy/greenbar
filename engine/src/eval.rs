//! Runs a compiled [`Program`].

use crate::call::{binary, call};
use crate::cell::Pos;
use crate::compile::{kind, op};
use crate::func::Func;
use crate::num;
use crate::operand::{Array, Cells, Operand, Range};
use crate::value::{Fault, Value};
use alloc::vec::Vec;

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
                op::BOOL | op::FAULT => r.take(1).map(|_| 0),
                // The constants that follow are skipped one by one.
                op::ARRAY => r.take(4).map(|_| 0),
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
            let answer = formula(&Cells(&values), now, code, &mut stack);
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

/// Runs one formula. `None` only if the byte code is damaged.
fn formula<'a>(
    cells: &Cells<'_, 'a>,
    now: u64,
    code: &'a [u8],
    stack: &mut Vec<Operand<'a>>,
) -> Option<Value<'a>> {
    let mut r = Reader(code);
    while let Some(code) = r.u8() {
        let operand = match code {
            op::MISSING => Operand::Missing,
            op::CELL => Operand::Range(Range {
                rows: 1,
                cols: 1,
                slots: r.take(2)?,
            }),
            op::RANGE => {
                let (rows, cols) = (r.u16()? as usize, r.u16()? as usize);
                let slots = r.take(rows * cols * 2)?;
                Operand::Range(Range { rows, cols, slots })
            }
            op::ARRAY => {
                let (rows, cols) = (r.u16()? as usize, r.u16()? as usize);
                let mut values = Vec::new();
                for _ in 0..rows * cols {
                    let tag = r.u8()?;
                    values.push(constant(tag, &mut r)?);
                }
                Operand::Array(Array { rows, cols, values })
            }
            op::NEG | op::PERCENT => {
                let a = [stack.pop()?];
                cells.lift(&a, |v| {
                    let n = v[0].number()?;
                    let n = if code == op::NEG {
                        n.checked_neg()
                    } else {
                        num::mul_div(n, 1, 100)
                    };
                    n.map(Value::Num).ok_or(Fault::Num)
                })
            }
            op::CALL => {
                let func = Func::from_code(r.u8()?)?;
                let count = r.u8()? as usize;
                let first = stack.len().checked_sub(count)?;
                if !func.accepts(count) {
                    return None;
                }
                let answer = call(cells, now, func, &stack[first..]);
                stack.truncate(first);
                answer.unwrap_or_else(|f| Value::Fault(f).into())
            }
            op::ADD..=op::GE => {
                let b = stack.pop()?;
                let pair = [stack.pop()?, b];
                cells.lift(&pair, |v| binary(code, v[0], v[1]))
            }
            _ => constant(code, &mut r)?.into(),
        };
        stack.push(operand);
    }
    let last = stack.pop()?;
    stack.is_empty().then(|| cells.one(&last))
}

fn constant<'a>(tag: u8, r: &mut Reader<'a>) -> Option<Value<'a>> {
    Some(match tag {
        op::NUM => Value::Num(r.number()?),
        op::BOOL => Value::Bool(r.u8()? != 0),
        op::TEXT => Value::Text(r.text()?),
        op::FAULT => Value::Fault(*Fault::ALL.get(r.u8()? as usize)?),
        _ => return None,
    })
}
