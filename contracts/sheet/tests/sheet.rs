use greenbar_engine::{cell, num::ONE};
use greenbar_sheet::{CellValue, Error, GreenbarSheet, GreenbarSheetClient, Payout, Sheet};
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{map, vec, Address, Env, Map, String, Vec};

const FILM: &str = include_str!("../../../samples/film.tsv");
const DOLLAR: i128 = 10_000_000;

fn at(name: &str) -> u32 {
    let (row, col) = cell::parse_a1(name).unwrap();
    cell::pos(0, row, col).unwrap()
}

fn sheet(env: &Env, tsv: &str, money_in: &str, payouts: &[(&str, &Address)]) -> Sheet {
    let mut cells = Map::new(env);
    for (name, text) in tsv.lines().filter_map(|l| l.split_once('\t')) {
        cells.set(at(name), String::from_str(env, text));
    }
    let mut lines = Vec::new(env);
    for (cell, to) in payouts {
        lines.push_back(Payout {
            to: (*to).clone(),
            cell: at(cell),
        });
    }
    Sheet {
        cells,
        tabs: vec![env, String::from_str(env, "Sheet1")],
        money_in: at(money_in),
        payouts: lines,
        editors: Map::new(env),
    }
}

struct World {
    env: Env,
    token: Address,
    payer: Address,
}

impl World {
    fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(1_798_572_831);
        let issuer = Address::generate(&env);
        let token = env.register_stellar_asset_contract_v2(issuer).address();
        let payer = Address::generate(&env);
        StellarAssetClient::new(&env, &token).mint(&payer, &(100_000_000 * DOLLAR));
        World { env, token, payer }
    }

    /// Dollars whose issuer can block an account.
    fn revocable() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        let asset = env.register_stellar_asset_contract_v2(Address::generate(&env));
        asset
            .issuer()
            .set_flag(soroban_sdk::testutils::IssuerFlags::RevocableFlag);
        let (token, payer) = (asset.address(), Address::generate(&env));
        StellarAssetClient::new(&env, &token).mint(&payer, &1_000);
        World { env, token, payer }
    }

    fn person(&self) -> Address {
        Address::generate(&self.env)
    }

    fn open(&self, sheet: &Sheet) -> GreenbarSheetClient<'_> {
        let id = self.env.register(GreenbarSheet, (&self.token, sheet));
        GreenbarSheetClient::new(&self.env, &id)
    }

    fn has(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.token).balance(who)
    }
}

#[test]
fn a_film_pays_everyone_in_order() {
    let w = World::new();
    let p: std::vec::Vec<Address> = (0..8).map(|_| w.person()).collect();
    let [agent, sales, bank, investors, crew, director, actor, producer] = &p[..] else {
        panic!()
    };
    let film = sheet(
        &w.env,
        FILM,
        "B3",
        &[
            ("E6", agent),
            ("E7", sales),
            ("E8", bank),
            ("E9", investors),
            ("E10", crew),
            ("E13", investors),
            ("E14", director),
            ("E15", actor),
            ("E16", producer),
        ],
    );
    let c = w.open(&film);

    // $250,000: the agents take their cut, the bank gets the rest, nobody else is reached.
    c.pay(&w.payer, &(250_000 * DOLLAR));
    assert_eq!(w.has(agent), 2_500 * DOLLAR);
    assert_eq!(w.has(sales), 37_125 * DOLLAR);
    assert_eq!(w.has(bank), 210_375 * DOLLAR);
    assert_eq!(w.has(investors), 0);

    // $2,750,000 more, sent straight to the address and settled by a stranger.
    TokenClient::new(&w.env, &w.token).transfer(&w.payer, &c.address, &(2_750_000 * DOLLAR));
    c.settle();
    // By hand: 3,000,000 - 30,000 - 445,500 - 432,000 - 720,000 - 90,000 = 1,282,500 of profit.
    assert_eq!(w.has(bank), 432_000 * DOLLAR);
    assert_eq!(w.has(crew), 90_000 * DOLLAR);
    assert_eq!(w.has(investors), (720_000 + 641_250) * DOLLAR);
    assert_eq!(w.has(director), 128_250 * DOLLAR);
    assert_eq!(w.has(actor), 71_187 * DOLLAR + DOLLAR / 2);
    assert_eq!(w.has(producer), 441_812 * DOLLAR + DOLLAR / 2);
    assert_eq!(w.has(&c.address), 0);

    // Nothing new came in, so nothing goes out.
    assert!(c.settle().is_empty());
    assert_eq!(c.state().received, 3_000_000 * DOLLAR);
    assert_eq!(
        c.values(&(3_000_000 * DOLLAR)).get(at("E12")),
        Some(CellValue::Number(1_282_500 * ONE))
    );
    assert_eq!(c.sheet(), film);
}

#[test]
fn fractions_are_never_overpaid() {
    let w = World::new();
    let (a, b, c) = (w.person(), w.person(), w.person());
    let s = sheet(
        &w.env,
        "A1\t0\nB1\t=A1/3\nB2\t=A1/3\nB3\t=A1/3",
        "A1",
        &[("B1", &a), ("B2", &b), ("B3", &c)],
    );
    let s = w.open(&s);
    s.pay(&w.payer, &10);
    assert_eq!(
        (w.has(&a), w.has(&b), w.has(&c), w.has(&s.address)),
        (3, 3, 3, 1)
    );
    // The leftover unit is still counted and goes out once it can be shared.
    s.pay(&w.payer, &2);
    assert_eq!((w.has(&a), w.has(&s.address)), (4, 0));
}

#[test]
fn a_sheet_that_pays_too_much_is_stopped() {
    let w = World::new();
    let a = w.person();
    let s = w.open(&sheet(
        &w.env,
        "A1\t0\nB1\t=IF(A1>50,A1*2,A1)",
        "A1",
        &[("B1", &a)],
    ));
    s.pay(&w.payer, &(50 * DOLLAR));
    assert_eq!(s.try_pay(&w.payer, &DOLLAR), Err(Ok(Error::PaysTooMuch)));
    assert_eq!(w.has(&a), 50 * DOLLAR);
}

#[test]
fn a_falling_share_is_not_clawed_back() {
    let w = World::new();
    let (a, b) = (w.person(), w.person());
    let tsv = "A1\t0\nB1\t=IF(A1>=100*10^0,20,A1)\nB2\t=A1-B1";
    let s = w.open(&sheet(&w.env, tsv, "A1", &[("B1", &a)]));
    s.pay(&w.payer, &(60 * DOLLAR));
    s.pay(&w.payer, &(60 * DOLLAR));
    assert_eq!((w.has(&a), w.has(&b)), (60 * DOLLAR, 0));
    assert_eq!(w.has(&s.address), 60 * DOLLAR);
}

#[test]
fn a_shortfall_follows_the_order_of_the_sheet() {
    let w = World::new();
    let (first, second, third) = (w.person(), w.person(), w.person());
    // Past 100 the third person's share drops from 50 to 10 and the others gain.
    let tsv = "A1\t0\nA2\t1000000000\nB1\t=A1*IF(A1>100/10^7,45%,25%)\nB2\t=A1*IF(A1>100/10^7,45%,25%)\nB3\t=A1-B1-B2";
    let s = w.open(&sheet(
        &w.env,
        tsv,
        "A1",
        &[("B1", &first), ("B2", &second), ("B3", &third)],
    ));
    s.pay(&w.payer, &100);
    assert_eq!((w.has(&first), w.has(&second), w.has(&third)), (25, 25, 50));
    // At 120 they should have 54, 54 and 12, but the third has had 50 already.
    s.pay(&w.payer, &20);
    assert_eq!((w.has(&first), w.has(&second), w.has(&third)), (45, 25, 50));
    // At 500 everyone is square again: 225, 225 and 50.
    s.pay(&w.payer, &380);
    assert_eq!(
        (w.has(&first), w.has(&second), w.has(&third)),
        (225, 225, 50)
    );
}

/// A sheet that splits the money evenly between many people.
fn even_split(w: &World, count: usize) -> (std::vec::Vec<Address>, GreenbarSheetClient<'_>) {
    // The host's test budget is for small calls; testnet runs show the real cost.
    w.env.cost_estimate().budget().reset_unlimited();
    let people: std::vec::Vec<Address> = (0..count).map(|_| w.person()).collect();
    let cells: std::vec::Vec<_> = (1..=count).map(|i| format!("B{i}")).collect();
    let mut tsv = std::string::String::from("A1\t0");
    for cell in &cells {
        tsv += &format!("\n{cell}\t=A1/{count}");
    }
    let pays: std::vec::Vec<_> = cells.iter().map(|c| c.as_str()).zip(&people).collect();
    let s = w.open(&sheet(&w.env, &tsv, "A1", &pays));
    (people, s)
}

#[test]
fn a_crowd_is_paid_in_turns() {
    let w = World::new();
    let (people, s) = even_split(&w, 70);
    let first = s.pay(&w.payer, &700).len();
    let rest = [(); 3].map(|()| s.settle().len());
    assert_eq!((first, rest), (30, [30, 10, 0]));
    assert!(people.iter().all(|p| w.has(p) == 10));
}

#[test]
fn a_crowd_of_blocked_people_does_not_hide_the_last_one() {
    let w = World::revocable();
    let (people, s) = even_split(&w, 41);
    for blocked in &people[..40] {
        StellarAssetClient::new(&w.env, &w.token).set_authorized(blocked, &false);
    }
    let sent = s.pay(&w.payer, &410);
    assert_eq!(sent, map![&w.env, (people[40].clone(), 10)]);
}

#[test]
fn one_blocked_person_does_not_hold_up_the_rest() {
    let w = World::revocable();
    let admin = StellarAssetClient::new(&w.env, &w.token);
    let (a, b) = (w.person(), w.person());
    admin.set_authorized(&a, &false);

    let s = w.open(&sheet(
        &w.env,
        "A1\t0\nB1\t=A1/2\nB2\t=A1/2",
        "A1",
        &[("B1", &a), ("B2", &b)],
    ));
    let sent = s.pay(&w.payer, &100);
    assert_eq!(sent, map![&w.env, (b.clone(), 50)]);
    assert_eq!(w.has(&s.address), 50);
    admin.set_authorized(&a, &true);
    assert_eq!(s.settle(), map![&w.env, (a.clone(), 50)]);
}

#[test]
fn only_the_named_person_types_in_a_cell() {
    let w = World::new();
    let (a, b, clerk) = (w.person(), w.person(), w.person());
    let tsv = "A1\t0\nA2\t25%\nB1\t=A1*A2\nB2\t=A1-B1";
    let mut s = sheet(&w.env, tsv, "A1", &[("B1", &a), ("B2", &b)]);
    s.editors.set(at("A2"), clerk.clone());
    let s = w.open(&s);
    assert_eq!(
        s.try_type_in(&a, &at("A2"), &ONE),
        Err(Ok(Error::NotYourCell))
    );
    assert_eq!(
        s.try_type_in(&clerk, &at("A1"), &ONE),
        Err(Ok(Error::NotYourCell))
    );
    s.type_in(&clerk, &at("A2"), &(ONE / 10));
    s.pay(&w.payer, &1_000);
    assert_eq!((w.has(&a), w.has(&b)), (100, 900));
}

#[test]
fn the_formulas_change_only_when_everyone_agrees() {
    let w = World::new();
    let (a, b) = (w.person(), w.person());
    let half = sheet(
        &w.env,
        "A1\t0\nB1\t=A1/2\nB2\t=A1/2",
        "A1",
        &[("B1", &a), ("B2", &b)],
    );
    let fifth = sheet(
        &w.env,
        "A1\t0\nB1\t=A1/5\nB2\t=A1-B1",
        "A1",
        &[("B1", &a), ("B2", &b)],
    );
    let s = w.open(&half);
    s.pay(&w.payer, &100);

    assert_eq!(
        s.try_propose(&w.person(), &fifth),
        Err(Ok(Error::NotPaidHere))
    );
    let first = s.propose(&b, &fifth);
    assert!(!s.agree(&b, &first), "one person cannot agree twice");
    assert_eq!(s.sheet(), half);

    // A new suggestion wipes the old votes, so nobody agrees to something unseen.
    let second = s.propose(&b, &fifth);
    assert_eq!(s.try_agree(&a, &first), Err(Ok(Error::NoProposal)));
    assert!(s.agree(&a, &second));
    assert_eq!(
        (s.sheet(), s.state().version, s.proposal()),
        (fifth, 2, None)
    );

    // History stays: a has had 50 of the 80 this deal gives them by 400.
    s.pay(&w.payer, &300);
    assert_eq!((w.has(&a), w.has(&b)), (80, 320));
}

#[test]
fn a_change_that_would_stop_the_payments_is_refused() {
    let w = World::new();
    let a = w.person();
    let s = w.open(&sheet(&w.env, "A1\t0\nB1\t=A1", "A1", &[("B1", &a)]));
    s.pay(&w.payer, &(100 * DOLLAR));
    let change = |tsv| s.try_propose(&a, &sheet(&w.env, tsv, "A1", &[("B1", &a)]));
    // Both are fine on an empty till, and both fail on the hundred already here.
    let (breaks, doubles) = ("A1\t0\nB1\t=IF(A1>50,1/0,A1)", "A1\t0\nB1\t=A1*2");
    assert_eq!(change(breaks), Err(Ok(Error::NotAnAmount)));
    assert_eq!(change(doubles), Err(Ok(Error::PaysTooMuch)));
    s.pay(&w.payer, &(10 * DOLLAR));
    assert_eq!((w.has(&a), s.state().version), (110 * DOLLAR, 1));
}

#[test]
fn time_can_release_money() {
    let w = World::new();
    let a = w.person();
    // A quarter each year from the start of 2027.
    let tsv = "A1\t0\nA2\t2027-01-01\nB1\t=A1*MIN(1,MAX(0,DATEDIF(A2,MAX(A2,TODAY()),\"Y\"))/4)";
    let s = w.open(&sheet(&w.env, tsv, "A1", &[("B1", &a)]));
    s.pay(&w.payer, &400);
    assert_eq!(w.has(&a), 0);
    w.env.ledger().set_timestamp(1_798_572_831 + 368 * 86_400);
    s.settle();
    assert_eq!(w.has(&a), 100);
}

#[test]
fn bad_sheets_are_refused_at_the_door() {
    let w = World::new();
    let a = w.person();
    let refuse = |tsv: &str, money: &str, pay: &[(&str, &Address)], want: Error| {
        let s = sheet(&w.env, tsv, money, pay);
        let result = w.env.try_invoke_contract::<(), Error>(
            &w.env.register(door::Door, ()),
            &soroban_sdk::Symbol::new(&w.env, "open"),
            soroban_sdk::vec![
                &w.env,
                soroban_sdk::IntoVal::into_val(&w.token, &w.env),
                soroban_sdk::IntoVal::into_val(&s, &w.env)
            ],
        );
        assert_eq!(result, Err(Ok(want)), "{tsv}");
    };
    refuse("A1\t0\nB1\t=A1+", "A1", &[("B1", &a)], Error::BadFormula);
    refuse("A1\t0\nB1\t=B1", "A1", &[("B1", &a)], Error::BadFormula);
    refuse("A1\thello\nB1\t=1", "A1", &[("B1", &a)], Error::NotAnInput);
    refuse("A1\t0\nB1\t=1/A1", "A1", &[("B1", &a)], Error::NotAnAmount);
    refuse("A1\t0\nB1\tme", "A1", &[("B1", &a)], Error::NotAnAmount);
    refuse("A1\t0\nB1\t=A1", "A1", &[], Error::NoPayouts);
}

/// Runs the constructor as an ordinary call, so its error can be read.
mod door {
    use super::*;
    use soroban_sdk::{contract, contractimpl};

    #[contract]
    pub struct Door;

    #[contractimpl]
    impl Door {
        pub fn open(env: Env, token: Address, sheet: Sheet) -> Result<(), Error> {
            GreenbarSheet::__constructor(env, token, sheet)
        }
    }
}
