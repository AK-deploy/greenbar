//! The functions a sheet may call, with the number of arguments each accepts.

macro_rules! functions {
    ($($id:ident $name:literal $min:literal..=$max:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Func { $($id),* }

        impl Func {
            pub const ALL: &'static [Func] = &[$(Func::$id),*];

            pub fn from_name(name: &str) -> Option<Func> {
                $(if name.eq_ignore_ascii_case($name) { return Some(Func::$id); })*
                None
            }

            pub fn from_code(code: u8) -> Option<Func> {
                Func::ALL.get(code as usize).copied()
            }

            pub fn name(self) -> &'static str {
                match self { $(Func::$id => $name),* }
            }

            pub fn accepts(self, count: usize) -> bool {
                match self { $(Func::$id => ($min..=$max).contains(&count)),* }
            }
        }
    };
}

functions! {
    Sum "SUM" 1..=64,
    Min "MIN" 1..=64,
    Max "MAX" 1..=64,
    Average "AVERAGE" 1..=64,
    Median "MEDIAN" 1..=64,
    Product "PRODUCT" 1..=64,
    Count "COUNT" 1..=64,
    CountA "COUNTA" 1..=64,
    Large "LARGE" 2..=2,
    Small "SMALL" 2..=2,
    SumProduct "SUMPRODUCT" 1..=16,
    SumIf "SUMIF" 2..=3,
    CountIf "COUNTIF" 2..=2,
    If "IF" 2..=3,
    Ifs "IFS" 2..=64,
    IfError "IFERROR" 2..=2,
    And "AND" 1..=64,
    Or "OR" 1..=64,
    Not "NOT" 1..=1,
    Choose "CHOOSE" 2..=64,
    Abs "ABS" 1..=1,
    Sign "SIGN" 1..=1,
    Int "INT" 1..=1,
    Round "ROUND" 2..=2,
    RoundUp "ROUNDUP" 2..=2,
    RoundDown "ROUNDDOWN" 2..=2,
    Trunc "TRUNC" 1..=2,
    Ceiling "CEILING" 2..=2,
    Floor "FLOOR" 2..=2,
    MRound "MROUND" 2..=2,
    Mod "MOD" 2..=2,
    Power "POWER" 2..=2,
    Sqrt "SQRT" 1..=1,
    Exp "EXP" 1..=1,
    Ln "LN" 1..=1,
    Pmt "PMT" 3..=5,
    VLookup "VLOOKUP" 3..=4,
    HLookup "HLOOKUP" 3..=4,
    XLookup "XLOOKUP" 3..=5,
    Lookup "LOOKUP" 2..=3,
    Match "MATCH" 2..=3,
    Index "INDEX" 2..=3,
    Date "DATE" 3..=3,
    Year "YEAR" 1..=1,
    Month "MONTH" 1..=1,
    Day "DAY" 1..=1,
    Days "DAYS" 2..=2,
    EDate "EDATE" 2..=2,
    EoMonth "EOMONTH" 2..=2,
    DatedIf "DATEDIF" 3..=3,
    Today "TODAY" 0..=0,
    Now "NOW" 0..=0,
}
