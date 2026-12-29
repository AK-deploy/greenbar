//! A spreadsheet that pays people.
//!
//! The contract holds the text of a spreadsheet. Whenever money reaches its
//! address it puts the running total into one cell, works the sheet out, and
//! pays each person whatever their own cell says they are still owed.
//!
//! Nobody owns it. The formulas can only be changed when every person the sheet
//! pays has agreed.
#![no_std]

extern crate alloc;

mod book;
mod types;

pub use types::*;

use book::{build, Run};
use soroban_sdk::{
    contract, contractimpl, contracttype, token::TokenClient, Address, Bytes, Env, Map, Vec,
};

const DAY: u32 = 17_280;
const KEEP_FOR: u32 = 120 * DAY;
const RENEW_BELOW: u32 = 90 * DAY;
/// The network allows 16 KB of events in a transaction, and every payment
/// writes one of about 300 bytes. The next settlement pays whoever is left.
const PAID_AT_ONCE: u32 = 30;

#[contracttype]
enum Key {
    /// [`Terms`], read by every call.
    Terms,
    Paid,
    Inputs,
    /// The full [`Sheet`], read only to show or replace it.
    Sheet,
    Proposal,
    LastProposal,
}

/// What a settlement needs, kept small so paying stays cheap.
#[contracttype]
#[derive(Clone)]
struct Terms {
    token: Address,
    decimals: u32,
    code: Bytes,
    money_in: u32,
    payouts: Vec<Payout>,
    editors: Map<u32, Address>,
    version: u32,
}

#[contract]
pub struct GreenbarSheet;

#[contractimpl]
impl GreenbarSheet {
    pub fn __constructor(env: Env, token: Address, sheet: Sheet) -> Result<(), Error> {
        let decimals = TokenClient::new(&env, &token).decimals();
        let terms = Terms {
            token,
            decimals,
            code: build(&env, &sheet)?,
            money_in: sheet.money_in,
            payouts: sheet.payouts.clone(),
            editors: sheet.editors.clone(),
            version: 1,
        };
        let inputs = Map::new(&env);
        // A sheet that fails on an empty till would fail its first payer.
        Self::owed(&env, &terms, &inputs, 0)?;
        let store = env.storage().instance();
        store.set(&Key::Terms, &terms);
        store.set(&Key::Inputs, &inputs);
        store.set(&Key::Paid, &Map::<Address, i128>::new(&env));
        env.storage().persistent().set(&Key::Sheet, &sheet);
        Self::keep_alive(&env);
        Ok(())
    }

    /// Pays money in and shares it out at once. Sending the token straight to
    /// this contract's address and calling [`settle`](Self::settle) does the same.
    pub fn pay(env: Env, from: Address, amount: i128) -> Result<Map<Address, i128>, Error> {
        from.require_auth();
        let here = env.current_contract_address();
        TokenClient::new(&env, &Self::terms(&env).token).transfer(&from, &here, &amount);
        Self::settle(env)
    }

    /// Pays everyone what the sheet says they are still owed. Anyone may call it.
    /// Returns what each person was just paid. If that is 30 people, there may be
    /// more to pay, and calling it again carries on down the sheet.
    pub fn settle(env: Env) -> Result<Map<Address, i128>, Error> {
        let terms = Self::terms(&env);
        let mut paid = Self::paid(&env);
        let token = TokenClient::new(&env, &terms.token);
        let here = env.current_contract_address();
        let balance = token.balance(&here);
        let received = balance + total(&paid);

        let owed = Self::owed(&env, &terms, &Self::inputs(&env), received)?;

        // Someone whose share has fallen keeps what they had, which can leave the
        // till short. The sheet's own order then decides who is paid first, and
        // later money makes up the rest.
        let mut left = balance;
        let mut sent = Map::new(&env);
        for to in terms.payouts.iter().map(|line| line.to) {
            if sent.len() == PAID_AT_ONCE {
                break;
            }
            let had = paid.get(to.clone()).unwrap_or(0);
            let amount = (owed.get(to.clone()).unwrap_or(0) - had).min(left);
            if amount <= 0 || sent.contains_key(to.clone()) {
                continue;
            }
            // One closed account must not hold up everybody else's money. Its
            // share stays here, and the next settlement tries again.
            if let Ok(Ok(())) = token.try_transfer(&here, &to, &amount) {
                left -= amount;
                paid.set(to.clone(), had + amount);
                sent.set(to, amount);
            }
        }
        env.storage().instance().set(&Key::Paid, &paid);
        Self::keep_alive(&env);
        Ok(sent)
    }

    /// Types a new number, with 18 decimal places, into a cell `by` looks after.
    pub fn type_in(env: Env, by: Address, cell: u32, value: i128) -> Result<(), Error> {
        by.require_auth();
        let terms = Self::terms(&env);
        if terms.editors.get(cell) != Some(by.clone()) {
            return Err(Error::NotYourCell);
        }
        let mut inputs = Self::inputs(&env);
        inputs.set(cell, value);
        env.storage().instance().set(&Key::Inputs, &inputs);
        Self::keep_alive(&env);
        Typed { cell, by, value }.publish(&env);
        Ok(())
    }

    /// Suggests a new sheet. It replaces any earlier suggestion.
    pub fn propose(env: Env, by: Address, sheet: Sheet) -> Result<u32, Error> {
        build(&env, &sheet)?;
        let store = env.storage().persistent();
        let id = store.get::<_, u32>(&Key::LastProposal).unwrap_or(0) + 1;
        store.set(&Key::LastProposal, &id);
        let proposal = Proposal {
            sheet,
            id,
            agreed: Vec::new(&env),
        };
        store.set(&Key::Proposal, &proposal);
        Self::agree(env, by, id)?;
        Ok(id)
    }

    /// Says yes to a suggestion. The last yes puts the new sheet in place.
    /// Returns whether it is now in place.
    pub fn agree(env: Env, by: Address, id: u32) -> Result<bool, Error> {
        by.require_auth();
        let mut terms = Self::terms(&env);
        if !terms.payouts.iter().any(|line| line.to == by) {
            return Err(Error::NotPaidHere);
        }
        let store = env.storage().persistent();
        let mut proposal: Proposal = store
            .get(&Key::Proposal)
            .filter(|p: &Proposal| p.id == id)
            .ok_or(Error::NoProposal)?;
        if !proposal.agreed.contains(&by) {
            proposal.agreed.push_back(by.clone());
        }
        Agreed { id, by }.publish(&env);
        Self::keep_alive(&env);
        let everyone = |line: Payout| proposal.agreed.contains(&line.to);
        if !terms.payouts.iter().all(everyone) {
            store.set(&Key::Proposal, &proposal);
            return Ok(false);
        }

        let sheet = proposal.sheet;
        terms.code = build(&env, &sheet)?;
        terms.money_in = sheet.money_in;
        terms.payouts = sheet.payouts.clone();
        terms.editors = sheet.editors.clone();
        terms.version += 1;
        // Numbers typed since the start stay, wherever the cell still takes them.
        let mut inputs = Map::new(&env);
        for (cell, value) in Self::inputs(&env).iter() {
            if sheet.editors.contains_key(cell) {
                inputs.set(cell, value);
            }
        }
        // A sheet that fails on the money already here would hold up the next payment.
        let received = Self::received(&env, &terms.token);
        Self::owed(&env, &terms, &inputs, received)?;
        env.storage().instance().set(&Key::Inputs, &inputs);
        env.storage().instance().set(&Key::Terms, &terms);
        store.set(&Key::Sheet, &sheet);
        store.remove(&Key::Proposal);
        Changed {
            version: terms.version,
        }
        .publish(&env);
        Ok(true)
    }

    /// The spreadsheet itself, exactly as typed.
    pub fn sheet(env: Env) -> Sheet {
        env.storage().persistent().get(&Key::Sheet).unwrap()
    }

    pub fn proposal(env: Env) -> Option<Proposal> {
        env.storage().persistent().get(&Key::Proposal)
    }

    pub fn state(env: Env) -> State {
        let terms = Self::terms(&env);
        State {
            received: Self::received(&env, &terms.token),
            token: terms.token,
            decimals: terms.decimals,
            paid: Self::paid(&env),
            inputs: Self::inputs(&env),
            version: terms.version,
        }
    }

    /// Every cell worked out by the contract, as if `received` had come in.
    pub fn values(env: Env, received: i128) -> Result<Map<u32, CellValue>, Error> {
        let terms = Self::terms(&env);
        let inputs = Self::inputs(&env);
        Run::new(
            &env,
            &terms.code,
            &inputs,
            terms.money_in,
            received,
            terms.decimals,
        )?
        .values(&env)
    }
}

impl GreenbarSheet {
    fn terms(env: &Env) -> Terms {
        env.storage().instance().get(&Key::Terms).unwrap()
    }

    fn paid(env: &Env) -> Map<Address, i128> {
        env.storage().instance().get(&Key::Paid).unwrap()
    }

    fn inputs(env: &Env) -> Map<u32, i128> {
        env.storage().instance().get(&Key::Inputs).unwrap()
    }

    /// What each person should have had by now, if the sheet can afford it.
    fn owed(
        env: &Env,
        terms: &Terms,
        inputs: &Map<u32, i128>,
        received: i128,
    ) -> Result<Map<Address, i128>, Error> {
        let run = Run::new(
            env,
            &terms.code,
            inputs,
            terms.money_in,
            received,
            terms.decimals,
        )?;
        let owed = run.owed(env, &terms.payouts, terms.decimals)?;
        if owed.values().iter().filter(|n| *n > 0).sum::<i128>() > received {
            return Err(Error::PaysTooMuch);
        }
        Ok(owed)
    }

    /// Everything that has ever reached the sheet.
    fn received(env: &Env, token: &Address) -> i128 {
        let balance = TokenClient::new(env, token).balance(&env.current_contract_address());
        balance + total(&Self::paid(env))
    }

    /// Pays rent for this sheet, and leaves out the code it shares with every
    /// other sheet: that is far dearer, and would land on whoever paid in last.
    fn keep_alive(env: &Env) {
        env.deployer().extend_ttl_for_contract_instance(
            env.current_contract_address(),
            RENEW_BELOW,
            KEEP_FOR,
        );
        let store = env.storage().persistent();
        for key in [Key::Sheet, Key::Proposal, Key::LastProposal] {
            if store.has(&key) {
                store.extend_ttl(&key, RENEW_BELOW, KEEP_FOR);
            }
        }
    }
}

fn total(amounts: &Map<Address, i128>) -> i128 {
    amounts.values().iter().sum()
}
