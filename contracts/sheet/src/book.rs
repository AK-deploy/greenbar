//! Turns the stored text into a program and the program into amounts.

use crate::types::{CellValue, Error, Sheet};
use alloc::vec;
use alloc::vec::Vec;
use greenbar_engine::{compile, num, Answers, Program, Value};
use soroban_sdk::{Address, Bytes, Env, Map, String};

fn read_text(text: &String) -> Result<alloc::string::String, Error> {
    let mut bytes = vec![0u8; text.len() as usize];
    text.copy_into_slice(&mut bytes);
    alloc::string::String::from_utf8(bytes).map_err(|_| Error::BadFormula)
}

/// Compiles the sheet and refuses one that could not pay anybody properly.
pub fn build(env: &Env, sheet: &Sheet) -> Result<Bytes, Error> {
    if sheet.payouts.is_empty() {
        return Err(Error::NoPayouts);
    }
    let mut texts = Vec::with_capacity(sheet.cells.len() as usize);
    for (pos, text) in sheet.cells.iter() {
        texts.push((pos, read_text(&text)?));
    }
    let mut tabs = Vec::new();
    for name in sheet.tabs.iter() {
        tabs.push(read_text(&name)?);
    }
    let cells: Vec<(u32, &str)> = texts.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let tabs: Vec<&str> = tabs.iter().map(|t| t.as_str()).collect();
    let code = compile(&cells, &tabs).map_err(|_| Error::BadFormula)?;

    let program = Program::load(&code).ok_or(Error::BadFormula)?;
    let inputs = core::iter::once(sheet.money_in).chain(sheet.editors.keys());
    for cell in inputs {
        if !program.is_number(cell) {
            return Err(Error::NotAnInput);
        }
    }
    Ok(Bytes::from_slice(env, &code))
}

/// A program loaded for one call, with the numbers it should run on.
pub struct Run {
    code: Vec<u8>,
    inputs: Vec<(u32, i128)>,
    now: u64,
}

impl Run {
    pub fn new(
        env: &Env,
        code: &Bytes,
        typed: &Map<u32, i128>,
        money_in: u32,
        received: i128,
        decimals: u32,
    ) -> Result<Self, Error> {
        let received = received
            .checked_mul(token_unit(decimals)?)
            .ok_or(Error::PaysTooMuch)?;
        let mut inputs: Vec<(u32, i128)> = typed.iter().collect();
        inputs.push((money_in, received));
        Ok(Run {
            code: code.to_alloc_vec(),
            inputs,
            now: env.ledger().timestamp(),
        })
    }

    fn with<T>(&self, read: impl FnOnce(&Answers) -> T) -> Result<T, Error> {
        let program = Program::load(&self.code).ok_or(Error::BadFormula)?;
        Ok(read(&program.run(&self.inputs, self.now)))
    }

    /// What each person should have had in total, in the token's smallest unit.
    pub fn owed(
        &self,
        env: &Env,
        sheet_payouts: &soroban_sdk::Vec<crate::types::Payout>,
        decimals: u32,
    ) -> Result<Map<Address, i128>, Error> {
        let unit = token_unit(decimals)?;
        self.with(|answers| {
            let mut owed = Map::new(env);
            for line in sheet_payouts.iter() {
                let Value::Num(amount) = answers.get(line.cell) else {
                    return Err(Error::NotAnAmount);
                };
                let amount = num::round_to(amount, unit, num::Rounding::Floor)
                    .ok_or(Error::PaysTooMuch)?
                    / unit;
                let so_far: i128 = owed.get(line.to.clone()).unwrap_or(0);
                let total = so_far.checked_add(amount).ok_or(Error::PaysTooMuch)?;
                owed.set(line.to, total);
            }
            Ok(owed)
        })?
    }

    pub fn values(&self, env: &Env) -> Result<Map<u32, CellValue>, Error> {
        self.with(|answers| {
            let mut out = Map::new(env);
            for (pos, value) in answers.iter() {
                let value = match value {
                    Value::Empty => continue,
                    Value::Num(n) => CellValue::Number(n),
                    Value::Bool(b) => CellValue::Logical(b),
                    Value::Text(t) => CellValue::Text(String::from_str(env, t)),
                    Value::Fault(f) => CellValue::Fault(String::from_str(env, f.label())),
                };
                out.set(pos, value);
            }
            out
        })
    }
}

/// The engine counts in 10^-18; a token counts in 10^-decimals.
fn token_unit(decimals: u32) -> Result<i128, Error> {
    18u32
        .checked_sub(decimals)
        .map(|places| 10i128.pow(places))
        .ok_or(Error::TokenTooFine)
}
