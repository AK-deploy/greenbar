//! Things that must hold for any input at all.

use greenbar_engine::{cell, compile, num, Program, Value};
use num::Rounding::{Down, Floor, Nearest, Up};
use proptest::prelude::*;

fn amount() -> impl Strategy<Value = i128> {
    -1_000_000_000_000_000_000_000_000_000i128..1_000_000_000_000_000_000_000_000_000
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// The 256-bit path agrees with plain arithmetic wherever that fits.
    #[test]
    fn mul_div_matches_small_arithmetic(a in any::<i64>(), b in any::<i64>(), d in any::<i64>()) {
        prop_assume!(d != 0);
        let (p, d) = (a as i128 * b as i128, d as i128);
        let (q, r) = (p / d, p % d);
        let away = if 2 * r.abs() >= d.abs() { p.signum() * d.signum() } else { 0 };
        prop_assert_eq!(num::mul_div(a as i128, b as i128, d), Some(q + away));
    }

    #[test]
    fn dividing_undoes_multiplying(a in amount(), b in 1_000_000_000i128..1_000_000_000_000_000_000_000_000) {
        let product = num::mul(a, b);
        prop_assume!(product.is_some());
        let back = num::div(product.unwrap(), b).unwrap();
        let slack = num::ONE / b + 1;
        prop_assert!((back - a).abs() <= slack, "{} {}", back, a);
    }

    #[test]
    fn rounding_stays_within_one_unit(x in amount(), digits in 0i32..8) {
        let unit = 10i128.pow(18 - digits as u32);
        for mode in [Nearest, Down, Up, Floor] {
            let r = num::round_digits(x, digits, mode).unwrap();
            prop_assert_eq!(r % unit, 0);
            prop_assert!((r - x).abs() <= unit);
        }
        prop_assert!(num::round_digits(x, digits, Floor).unwrap() <= x + num::EPSILON);
    }

    #[test]
    fn square_roots_square_back(x in 0i128..1_000_000_000_000_000_000_000_000) {
        let r = num::sqrt(x).unwrap();
        let back = num::mul(r, r).unwrap();
        prop_assert!((back - x).abs() <= 3 * (r / num::ONE + 1), "{} {}", back, x);
    }

    /// Any text at all is a compiled cell or a stated problem, never a crash.
    #[test]
    fn any_text_is_safe(text in "\\PC{0,60}", formula in "=[-+*/^%(),:<>=!A-F0-9. \"$']{0,40}") {
        let cells = [(0, text.as_str()), (1, formula.as_str()), (2, "3")];
        if let Ok(bytes) = compile(&cells, &["S"]) {
            Program::load(&bytes).unwrap().run(&[], 0);
        }
    }

    /// Damaged bytes are refused or run to an error, never a crash.
    #[test]
    fn damaged_programs_are_safe(at in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let cells = [(0, "5"), (1, "=SUM(A1:C1)*2"), (2, "=VLOOKUP(A1,A1:B1,2,0)"), (3, "text")];
        let cells: Vec<_> = cells.iter().map(|(i, t)| (cell::pos(0, i + 1, *i).unwrap(), *t)).collect();
        let mut bytes = compile(&cells, &["S"]).unwrap();
        let i = at.index(bytes.len());
        bytes[i] = byte;
        if let Some(program) = Program::load(&bytes) {
            program.run(&[], 0);
        }
    }

    /// The order cells are handed over in cannot change the program.
    #[test]
    fn cell_order_does_not_matter(numbers in prop::collection::vec(-999i32..999, 1..30)) {
        let texts: Vec<String> = numbers.iter().map(|n| n.to_string()).collect();
        let mut cells: Vec<(u32, &str)> = texts.iter().enumerate()
            .map(|(i, t)| (cell::pos(0, i as u32, 0).unwrap(), t.as_str())).collect();
        cells.push((cell::pos(0, 0, 1).unwrap(), "=SUM(A:A)"));
        let forward = compile(&cells, &["S"]).unwrap();
        cells.reverse();
        prop_assert_eq!(&forward, &compile(&cells, &["S"]).unwrap());
        let total: i32 = numbers.iter().sum();
        let program = Program::load(&forward).unwrap();
        prop_assert_eq!(program.run(&[], 0).get(1), Value::Num(num::from_int(total as i64)));
    }
}
