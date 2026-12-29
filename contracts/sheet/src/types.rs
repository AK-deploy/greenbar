use soroban_sdk::{contracterror, contractevent, contracttype, Address, Map, String, Vec};

/// A spreadsheet and what to do with it. Cells are named by the packed number
/// `sheet << 26 | row << 10 | column`, all counted from zero.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// The text of every filled cell, exactly as typed.
    pub cells: Map<u32, String>,
    /// The names of the tabs, in order.
    pub tabs: Vec<String>,
    /// The cell that always holds all the money received so far.
    pub money_in: u32,
    /// Who is paid, and the cell that says how much they should have had so far.
    pub payouts: Vec<Payout>,
    /// Who may type a new number, and in which cell.
    pub editors: Map<u32, Address>,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Payout {
    pub to: Address,
    pub cell: u32,
}

/// Where the money stands.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub token: Address,
    pub decimals: u32,
    /// Everything ever received, in the token's smallest unit.
    pub received: i128,
    /// Everything ever paid to each person.
    pub paid: Map<Address, i128>,
    /// Numbers typed since the sheet was made, with 18 decimal places.
    pub inputs: Map<u32, i128>,
    /// Goes up by one each time the sheet itself is changed.
    pub version: u32,
}

/// A change waiting for everyone's yes.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub sheet: Sheet,
    pub id: u32,
    pub agreed: Vec<Address>,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum CellValue {
    Number(i128),
    Logical(bool),
    Text(String),
    /// Such as `#DIV/0!`.
    Fault(String),
}

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    /// A cell cannot be understood. The engine names the cell off-chain.
    BadFormula = 1,
    /// `money_in` or an editor's cell does not hold a plain number.
    NotAnInput = 2,
    /// A payout cell shows an error or text instead of a number.
    NotAnAmount = 3,
    /// The sheet asks to pay out more than has come in.
    PaysTooMuch = 4,
    /// The sheet pays nobody.
    NoPayouts = 5,
    /// This person may not type in this cell.
    NotYourCell = 6,
    /// Only the people the sheet pays may change it.
    NotPaidHere = 7,
    /// There is no such change to agree to.
    NoProposal = 8,
    /// The token uses more than 18 decimal places.
    TokenTooFine = 9,
}

#[contractevent]
#[derive(Clone, Debug, PartialEq)]
pub struct Paid {
    #[topic]
    pub to: Address,
    pub amount: i128,
}

/// A payment that could not be delivered; the next settlement tries again.
#[contractevent]
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    #[topic]
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    #[topic]
    pub cell: u32,
    pub by: Address,
    pub value: i128,
}

#[contractevent]
#[derive(Clone, Debug, PartialEq)]
pub struct Agreed {
    #[topic]
    pub id: u32,
    pub by: Address,
}

#[contractevent]
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    #[topic]
    pub version: u32,
}
