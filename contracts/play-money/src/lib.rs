//! Hands out test dollars, so anyone can try a sheet without owning anything.
//! It is the administrator of a testnet asset that is worth nothing.
#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractimpl, symbol_short, token::StellarAssetClient,
    Address, Env, Map, Symbol,
};

const TOKEN: Symbol = symbol_short!("TOKEN");
/// Ten million, at 7 decimal places.
const MOST: i128 = 10_000_000_0000000;

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    BadAmount = 1,
}

#[contractclient(name = "SheetClient")]
pub trait Sheet {
    fn settle(env: Env) -> Map<Address, i128>;
}

#[contract]
pub struct PlayMoney;

#[contractimpl]
impl PlayMoney {
    pub fn __constructor(env: Env, token: Address) {
        env.storage().instance().set(&TOKEN, &token);
    }

    /// Makes new play money at `to`.
    pub fn give(env: Env, to: Address, amount: i128) -> Result<(), Error> {
        if !(1..=MOST).contains(&amount) {
            return Err(Error::BadAmount);
        }
        let token: Address = env.storage().instance().get(&TOKEN).unwrap();
        StellarAssetClient::new(&env, &token).mint(&to, &amount);
        env.storage().instance().extend_ttl(1_000_000, 2_000_000);
        Ok(())
    }

    /// Sends new play money to a sheet and lets it share the money out.
    pub fn pay(env: Env, sheet: Address, amount: i128) -> Result<Map<Address, i128>, Error> {
        Self::give(env.clone(), sheet.clone(), amount)?;
        Ok(SheetClient::new(&env, &sheet).settle())
    }
}
