//! Answers a person can check in Excel, one formula per line.

use greenbar_engine::{cell, compile, num, Fault, Problem, Program, Value};

const NOW: u64 = 1_798_572_831; // 29 December 2026, 19:33:51 UTC

/// A small table every formula below can read.
const TABLE: &[(&str, &str)] = &[
    ("A1", "Tier"),
    ("B1", "From"),
    ("C1", "Rate"),
    ("A2", "Low"),
    ("B2", "0"),
    ("C2", "5%"),
    ("A3", "Mid"),
    ("B3", "1000"),
    ("C3", "8%"),
    ("A4", "High"),
    ("B4", "5000"),
    ("C4", "12%"),
    ("A5", "Top"),
    ("B5", "20000"),
    ("C5", "15%"),
    ("E1", "-7.5"),
    ("E2", "'12"),
    ("E3", "TRUE"),
    ("E4", "2026-01-31"),
    ("E5", "=1/0"),
];

fn at(name: &str) -> u32 {
    let (row, col) = cell::parse_a1(name).unwrap();
    cell::pos(0, row, col).unwrap()
}

fn try_eval(formula: &str) -> Result<String, Problem> {
    let mut cells: Vec<(u32, &str)> = TABLE.iter().map(|(a, t)| (at(a), *t)).collect();
    cells.push((at("Z99"), formula));
    let bytes = compile(&cells, &["Sheet1"]).map_err(|e| e.problem)?;
    let program = Program::load(&bytes).unwrap();
    let answers = program.run(&[], NOW);
    Ok(show(answers.get(at("Z99"))))
}

fn eval(formula: &str) -> String {
    try_eval(formula).unwrap_or_else(|p| panic!("{formula}: {p}"))
}

/// Numbers to 9 decimal places, trailing zeros dropped.
fn show(value: Value) -> String {
    match value {
        Value::Empty => "".into(),
        Value::Bool(b) => b.to_string().to_uppercase(),
        Value::Text(t) => t.into(),
        Value::Fault(f) => f.label().into(),
        Value::Num(n) => {
            let n = num::round_digits(n, 9, num::Rounding::Nearest).unwrap();
            let (sign, n) = (if n < 0 { "-" } else { "" }, n.unsigned_abs());
            let text = format!("{sign}{}.{:018}", n / 10u128.pow(18), n % 10u128.pow(18));
            text.trim_end_matches('0').trim_end_matches('.').into()
        }
    }
}

macro_rules! answers {
    ($name:ident: $($formula:literal => $want:literal),* $(,)?) => {
        #[test]
        fn $name() {
            $(assert_eq!(eval($formula), $want, "{}", $formula);)*
        }
    };
}

answers! { arithmetic:
    "=1+2*3" => "7", "=(1+2)*3" => "9", "=2^3^2" => "64", "=-2^2" => "4", "=0-2^2" => "-4",
    "=10%" => "0.1", "=200*10%" => "20", "=1/3*3=1" => "TRUE", "=0.1+0.2=0.3" => "TRUE",
    "=7/2" => "3.5", "=1/0" => "#DIV/0!", "=1e3+1.5E-1" => "1000.15", "=--5" => "5",
    "=2^0.5" => "1.414213562", "=4^-1" => "0.25", "=0^0" => "#NUM!", "=(0-8)^(1/3)" => "#NUM!",
    "= 1 + 1 " => "2", "=.5+5." => "5.5",
}

answers! { kinds:
    "=E2+1" => "13", "=E3+1" => "2", "=A2+1" => "#VALUE!", "=Q50+1" => "1", "=Q50" => "0",
    "=\"3\"*2" => "6", "=\"a\"=\"A\"" => "TRUE", "=\"b\">\"a\"" => "TRUE", "=\"a\">99" => "TRUE",
    "=TRUE>\"zz\"" => "TRUE", "=Q50=0" => "TRUE", "=Q50=\"\"" => "TRUE", "=1<>2" => "TRUE",
    "=\"say \"\"hi\"\"\"" => "say \"hi\"", "=E5" => "#DIV/0!", "=B2:B3+1" => "#VALUE!",
    "=#N/A" => "#N/A", "=IFERROR(#DIV/0!,1)" => "1", "=ISBLANK(Q50)" => "TRUE", "=ISBLANK(A1)" => "FALSE",
    "=ISNUMBER(B2)" => "TRUE", "=ISNUMBER(E2)" => "FALSE", "=ISTEXT(E2)" => "TRUE", "=ISERROR(E5)" => "TRUE",
    "=ISNA(E5)" => "FALSE", "=IFNA(E5,1)" => "#DIV/0!", "=IFNA(#N/A,1)" => "1",
}

answers! { totals:
    "=SUM(B2:B5)" => "26000", "=SUM(A1:C5)" => "26000.4", "=SUM(1,\"2\",TRUE)" => "4",
    "=SUM(E2:E3)" => "0", "=SUM(A1,E2,E3,5)" => "5", "=COUNT(E2,E3)" => "0", "=AND(A1,TRUE)" => "TRUE",
    "=SUM(A1+1)" => "#VALUE!", "=SUM(E1:E5)" => "#DIV/0!", "=MIN(B2:B5,3)" => "0", "=MAX(B:B)" => "20000",
    "=AVERAGE(B2:B5)" => "6500", "=AVERAGE(Q1:Q9)" => "#DIV/0!", "=MEDIAN(B2:B5)" => "3000",
    "=MEDIAN(5,1,3)" => "3", "=PRODUCT(2,3,4)" => "24", "=PRODUCT(Q1:Q3)" => "0",
    "=COUNT(A1:C5)" => "8", "=COUNTA(A1:C5)" => "15", "=COUNT(1,\"2\",\"x\")" => "2",
    "=LARGE(B2:B5,2)" => "5000", "=SMALL(B2:B5,2)" => "1000", "=LARGE(B2:B5,5)" => "#NUM!",
    "=SUMPRODUCT(B2:B5,C2:C5)" => "3680", "=SUMPRODUCT(B2:B5,C2:C4)" => "#VALUE!",
}

answers! { conditions:
    "=SUMIF(B2:B5,\">=1000\")" => "26000", "=SUMIF(A2:A5,\"mid\",B2:B5)" => "1000",
    "=SUMIF(A2:A5,\"*o*\",B2:B5)" => "20000", "=COUNTIF(A2:A5,\"?i*\")" => "2",
    "=COUNTIF(A2:A5,\"<>Low\")" => "3", "=COUNTIF(B2:B5,0)" => "1", "=COUNTIF(B2:B5,\"<\"\"\")" => "0",
    "=IF(B3>500,\"yes\",\"no\")" => "yes", "=IF(FALSE,1)" => "FALSE", "=IF(TRUE,,5)" => "0",
    "=IF(TRUE,1,1/0)" => "1", "=IFS(B3<5,1,B3>5,2)" => "2", "=IFS(FALSE,1)" => "#N/A",
    "=IFERROR(1/0,9)" => "9", "=IFERROR(4,9)" => "4", "=AND(TRUE,1,B3>0)" => "TRUE",
    "=OR(FALSE,0)" => "FALSE", "=NOT(0)" => "TRUE", "=CHOOSE(2,10,20,30)" => "20",
    "=CHOOSE(4,10,20,30)" => "#VALUE!", "=AND(A2:A5)" => "#VALUE!",
}

answers! { many_conditions:
    "=SUMIFS(B2:B5,B2:B5,\">0\",A2:A5,\"<>Top\")" => "6000", "=COUNTIFS(B2:B5,\">0\",C2:C5,\"<0.15\")" => "2",
    "=AVERAGEIF(B2:B5,\">0\")" => "8666.666666667", "=AVERAGEIFS(C2:C5,B2:B5,\">=5000\")" => "0.135",
    "=AVERAGEIF(B2:B5,\"<0\")" => "#DIV/0!", "=MAXIFS(B2:B5,C2:C5,\"<10%\")" => "1000",
    "=MINIFS(B2:B5,B2:B5,\">0\")" => "1000", "=MAXIFS(B2:B5,B2:B5,\"<0\")" => "0",
    "=SUMIFS(B2:B5,A2:A4,\"Low\")" => "#VALUE!", "=COUNTIF(B2:B5,Q50)" => "1",
    "=SUM(SUMIFS(B2:B5,A2:A5,{\"Low\",\"Mid\",\"Top\"}))" => "21000",
    "=RANK(5000,B2:B5)" => "2", "=RANK(5000,B2:B5,1)" => "3", "=RANK(7,B2:B5)" => "#N/A",
    "=SWITCH(2,1,10,2,20)" => "20", "=SWITCH(9,1,10,5)" => "5", "=SWITCH(9,1,10)" => "#N/A",
}

answers! { arrays:
    "=SUMPRODUCT((A2:A5=\"Mid\")*B2:B5)" => "1000", "=SUMPRODUCT((B2:B5>0)*(C2:C5<0.13)*B2:B5)" => "6000",
    "=SUMPRODUCT(--(B2:B5>0))" => "3", "=SUM(B2:B5*C2:C5)" => "3680", "=SUM(B2:C5*{1,0})" => "26000",
    "=SUMPRODUCT(1/COUNTIF(A2:A5,A2:A5))" => "4", "=SUM(IF(B2:B5>900,1,0))" => "3",
    "=LOOKUP(7000,{0,1000,5000},{0.05,0.08,0.12})" => "0.12", "=SUM({1,2;3,4})" => "10",
    "=INDEX({1,2;3,-4},2,2)" => "-4", "=SUM(INDEX(B2:C5,0,1))" => "26000", "=SUM(INDEX(B2:C5,2,0))" => "1000.08",
    "=MAX(ABS(E1:E1))" => "7.5", "=SUM(B2:B5+B2:B3)" => "#N/A", "=SUMPRODUCT(MATCH({1000,5000},B2:B5,0))" => "5",
    // Marginal commission: 5% to 1,000, 8% to 5,000, 12% above, on 7,000.
    "=SUMPRODUCT((7000>{0,1000,5000})*(7000-{0,1000,5000})*{0.05,0.03,0.04})" => "610",
}

answers! { places:
    "=ROW()" => "99", "=ROW(B7)" => "7", "=COLUMN(C1)" => "3", "=ROWS(A1:B5)" => "5", "=COLUMNS(A:C)" => "3",
    "=ROW(Sheet1!B7)" => "7", "=ROW('Sheet1'!B7)" => "7", "=ROWS(A:A)" => "1048576",
}

answers! { rounding:
    "=ROUND(2.5,0)" => "3", "=ROUND(-2.5,0)" => "-3", "=ROUND(1.005,2)" => "1.01",
    "=ROUND(1234.5,-2)" => "1200", "=ROUNDUP(1.001,2)" => "1.01", "=ROUNDUP(-1.1,0)" => "-2",
    "=ROUNDDOWN(1.999,2)" => "1.99", "=ROUNDDOWN(-1.9,0)" => "-1", "=ROUNDDOWN(1/3*3,0)" => "1",
    "=INT(-7.5)" => "-8", "=TRUNC(-7.5)" => "-7", "=TRUNC(7.567,1)" => "7.5",
    "=CEILING(2.1,0.5)" => "2.5", "=CEILING(-2.5,2)" => "-2", "=CEILING(-2.5,-2)" => "-4",
    "=CEILING(2.5,-2)" => "#NUM!", "=FLOOR(2.9,0.5)" => "2.5", "=FLOOR(-2.5,2)" => "-4",
    "=FLOOR(-2.5,-2)" => "-2", "=FLOOR(1,0)" => "#DIV/0!", "=MROUND(10,3)" => "9",
    "=MROUND(-10,-3)" => "-9", "=MROUND(5,-2)" => "#NUM!", "=MOD(-3,2)" => "1",
    "=MOD(3,-2)" => "-1", "=MOD(1,0.1)" => "0", "=MOD(5,0)" => "#DIV/0!", "=ABS(E1)" => "7.5",
    "=SIGN(E1)" => "-1",
}

answers! { powers_and_loans:
    "=SQRT(2)" => "1.414213562", "=SQRT(-1)" => "#NUM!", "=EXP(1)" => "2.718281828",
    "=LN(10)" => "2.302585093", "=LN(0)" => "#NUM!", "=POWER(1.05,10)" => "1.628894627",
    "=PMT(0.08/12,10,10000)" => "-1037.032089359", "=PMT(0,10,1000)" => "-100",
    "=PMT(0.06/12,18*12,0,50000)" => "-129.081160868",
}

answers! { lookups:
    "=VLOOKUP(7000,B2:C5,2)" => "0.12", "=VLOOKUP(7000,B2:C5,2,FALSE)" => "#N/A",
    "=VLOOKUP(\"mid\",A2:C5,3,0)" => "0.08", "=VLOOKUP(-1,B2:C5,2)" => "#N/A",
    "=VLOOKUP(0,B2:C5,3)" => "#REF!", "=HLOOKUP(\"Rate\",A1:C5,4,FALSE)" => "0.12",
    "=XLOOKUP(\"Top\",A2:A5,C2:C5)" => "0.15", "=XLOOKUP(\"no\",A2:A5,C2:C5,-1)" => "-1",
    "=XLOOKUP(1500,B2:B5,C2:C5,0,-1)" => "0.08", "=XLOOKUP(1500,B2:B5,C2:C5,0,1)" => "0.12",
    "=_xlfn.XLOOKUP(\"Low\",A2:A5,B2:B5)" => "0",
    "=LOOKUP(20000,B2:B5,C2:C5)" => "0.15",
    "=VLOOKUP(7000,B2:C5,2,)" => "#N/A", "=MATCH(7000,B2:B5,)" => "#N/A", "=XLOOKUP(1,B2:B5,C2:C5,)" => "#N/A",
    "=XLOOKUP(\"*\",A2:A5,B2:B5)" => "#N/A", "=XLOOKUP(1000,B2:B5,A2:A5,,0,-1)" => "Mid", "=MATCH(1000,B2:B5,0)" => "2",
    "=MATCH(4999,B2:B5)" => "2", "=MATCH(\"x\",A2:A5,0)" => "#N/A",
    "=MATCH(5,{1,9,3})" => "#N/A", "=MATCH(9,{1,9,3})" => "#N/A", "=MATCH(9.9E+307,{1,9,3})" => "3",
    "=LOOKUP(2,1/(A2:A5<>\"Top\")/C2:C5,B2:B5)" => "#N/A", "=LOOKUP(2,1/(C2:C5<0.1),B2:B5)" => "1000",
    "=VLOOKUP(Q50,Q1:R9,2,0)" => "#N/A", "=MATCH(Q50,B2:B5,0)" => "1", "=MATCH(5,{9,5,1},-1)" => "2", "=MATCH(6,{9,5,1},-1)" => "1",
    "=MATCH(5,{1,5,5,7})" => "3", "=MATCH(5,{1,5,5,7},0)" => "2", "=XLOOKUP(5,{1,9,3},{10,20,30},,-1)" => "30",
    "=INDEX(B2:C5,3,2)" => "0.12", "=INDEX(B2:B5,2)" => "1000", "=INDEX(B2:C5,9,1)" => "#REF!",
    "=INDEX(C2:C5,MATCH(6000,B2:B5,1))" => "0.12",
}

answers! { dates:
    "=DATE(2026,12,31)" => "46387", "=DATE(2026,13,1)" => "46388", "=DATE(2026,3,0)" => "46081",
    "=YEAR(E4)" => "2026", "=MONTH(E4)" => "1", "=DAY(E4)" => "31", "=EDATE(E4,1)" => "46081",
    "=EOMONTH(E4,0)" => "46053", "=DAYS(E4,DATE(2025,12,31))" => "31",
    "=DATEDIF(DATE(2024,2,29),E4,\"Y\")" => "1", "=DATEDIF(DATE(2024,2,29),E4,\"M\")" => "23",
    "=DATEDIF(E4,DATE(2020,1,1),\"D\")" => "#NUM!", "=TODAY()" => "46385",
    "=NOW()>TODAY()" => "TRUE",
    "=WEEKDAY(DATE(2026,12,30))" => "4", "=WEEKDAY(DATE(2026,12,30),2)" => "3", "=WEEKDAY(DATE(2026,12,30),16)" => "5",
    "=WEEKDAY(DATE(2026,12,30),17)" => "4", "=WEEKDAY(DATE(2026,12,30),3)" => "2", "=WEEKDAY(DATE(2026,12,27),2)" => "7", "=YEAR(-1)" => "#NUM!",
    "=DATE(1900,1,1)" => "1", "=MONTH(TRUE)" => "1", "=DAY(59)" => "28", "=DAY(60)" => "29", "=MONTH(61)" => "3",
    "=DATE(1900,3,1)" => "61", "=DAY(0)" => "0", "=DATE(2025,1,1)" => "45658",
}

#[test]
fn refuses_what_it_cannot_do() {
    let syntax = |f: &str| assert!(matches!(try_eval(f), Err(Problem::Syntax(_))), "{f}");
    for f in [
        "=",
        "=1+",
        "=(1",
        "=1)",
        "=\"a",
        "=\"a\"&\"b\"",
        "={1,A1}",
        "={1,2;3}",
        "={1,2",
        "=ROW(A1:A2)",
        "=#REF!+1",
        "=#OOPS",
        "=A2:",
        "=A",
        "=FOO",
        "=A0",
    ] {
        syntax(f);
    }
    assert_eq!(
        try_eval("=RAND()"),
        Err(Problem::UnknownFunction("RAND".into()))
    );
    assert_eq!(try_eval("=ROUND(1)"), Err(Problem::WrongArguments("ROUND")));
    assert_eq!(
        try_eval("=Nope!A1"),
        Err(Problem::UnknownSheet("Nope".into()))
    );
    assert_eq!(try_eval("=Z99+1"), Err(Problem::Circular));
    assert_eq!(try_eval("=SUM(A1:ZZ9999)"), Err(Problem::RangeTooLarge));
    assert_eq!(
        try_eval(&format!("={}1{}", "(".repeat(60), ")".repeat(60))),
        Err(Problem::TooDeep)
    );
}

#[test]
fn chains_run_in_order_and_loops_are_refused() {
    let cells = [(at("A1"), "=B1*2"), (at("B1"), "=C1+1"), (at("C1"), "20")];
    let bytes = compile(&cells, &["S"]).unwrap();
    let program = Program::load(&bytes).unwrap();
    assert_eq!(program.run(&[], 0).get(at("A1")), Value::Num(42 * num::ONE));
    // An input replaces a typed number, never a formula's cell by accident.
    assert!(program.is_number(at("C1")) && !program.is_number(at("B1")));
    assert_eq!(
        program.run(&[(at("C1"), 0)], 0).get(at("A1")),
        Value::Num(2 * num::ONE)
    );
    assert_eq!(program.reads(at("A1")), vec![at("B1")]);

    let looped = [(at("A1"), "=B1"), (at("B1"), "=C1"), (at("C1"), "=A1")];
    assert_eq!(
        compile(&looped, &["S"]).unwrap_err().problem,
        Problem::Circular
    );
}

#[test]
fn sheets_can_read_each_other() {
    let on = |sheet, name| {
        let (r, c) = cell::parse_a1(name).unwrap();
        cell::pos(sheet, r, c).unwrap()
    };
    let cells = [
        (on(0, "A1"), "='Box office'!B2*2"),
        (on(1, "B2"), "21"),
        (on(1, "B3"), "=main!A1"),
    ];
    let bytes = compile(&cells, &["Main", "Box office"]).unwrap();
    let program = Program::load(&bytes).unwrap();
    assert_eq!(
        program.run(&[], 0).get(on(1, "B3")),
        Value::Num(42 * num::ONE)
    );
}

#[test]
fn faults_travel() {
    let bytes = compile(
        &[
            (at("A1"), "=1/0"),
            (at("A2"), "=A1+1"),
            (at("A3"), "=SUM(A1:A2)"),
        ],
        &["S"],
    )
    .unwrap();
    let program = Program::load(&bytes).unwrap();
    assert_eq!(program.run(&[], 0).get(at("A3")), Value::Fault(Fault::Div0));
}
