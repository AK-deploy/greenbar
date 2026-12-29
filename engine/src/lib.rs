//! A small spreadsheet engine that gives the same answer everywhere.
//!
//! [`compile()`] turns cell text into a flat byte program. [`Program::run`] works
//! out every cell. The crate is `no_std`, uses no floating point and never reads
//! the outside world, so a contract and a web page that run the same program on
//! the same inputs get the same digits.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod call;
pub mod cell;
mod compile;
pub mod date;
mod eval;
mod func;
mod lookup;
pub mod num;
mod operand;
mod value;

pub use compile::{compile, read_literal, CompileError, Literal, Problem, MAX_CELLS, MAX_TEXT};
pub use eval::{Answers, Program};
pub use func::Func;
pub use value::{Fault, Value};
