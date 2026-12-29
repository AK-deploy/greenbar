//! Exact decimal numbers: an `i128` holding 18 decimal places.
//!
//! Spreadsheets use binary floating point, which no two machines are obliged to
//! round the same way. Money needs one answer, so every number here is a whole
//! count of 10^-18. All operations return `None` instead of overflowing.

/// 1.0
pub const ONE: i128 = 1_000_000_000_000_000_000;

/// Two numbers closer than this are the same number.
///
/// It plays the part of Excel's 15-digit comparison: `1/3*3` equals `1`.
/// It is a hundredth of the smallest unit a Stellar asset can carry.
pub const EPSILON: i128 = 1_000_000_000;

const LN2: i128 = 693_147_180_559_945_309;

pub fn add(a: i128, b: i128) -> Option<i128> {
    a.checked_add(b)
}

pub fn sub(a: i128, b: i128) -> Option<i128> {
    a.checked_sub(b)
}

pub fn mul(a: i128, b: i128) -> Option<i128> {
    mul_div(a, b, ONE)
}

pub fn div(a: i128, b: i128) -> Option<i128> {
    mul_div(a, ONE, b)
}

/// `a * b / d`, rounded half away from zero, with a 256-bit product.
pub fn mul_div(a: i128, b: i128, d: i128) -> Option<i128> {
    if d == 0 {
        return None;
    }
    let negative = (a < 0) ^ (b < 0) ^ (d < 0);
    let d = d.unsigned_abs();
    let (hi, lo) = wide_mul(a.unsigned_abs(), b.unsigned_abs());
    let (q, r) = wide_div(hi, lo, d)?;
    let q = if r >= d - r { q.checked_add(1)? } else { q };
    let q = i128::try_from(q).ok()?;
    Some(if negative { -q } else { q })
}

fn wide_mul(a: u128, b: u128) -> (u128, u128) {
    const LOW: u128 = u64::MAX as u128;
    let (a1, a0) = (a >> 64, a & LOW);
    let (b1, b0) = (b >> 64, b & LOW);
    let low = a0 * b0;
    let mid1 = a1 * b0 + (low >> 64);
    let mid2 = a0 * b1 + (mid1 & LOW);
    (
        a1 * b1 + (mid1 >> 64) + (mid2 >> 64),
        (mid2 << 64) | (low & LOW),
    )
}

/// Divides a 256-bit number; `None` when the quotient does not fit 128 bits.
fn wide_div(hi: u128, lo: u128, d: u128) -> Option<(u128, u128)> {
    if hi == 0 {
        return Some((lo / d, lo % d));
    }
    if hi >= d {
        return None;
    }
    if d <= u64::MAX as u128 {
        // Schoolbook division by one 64-bit limb: the common case, d = 10^18.
        let step = |rem: u128, limb: u128| {
            let n = (rem << 64) | limb;
            (n / d, n % d)
        };
        let (q1, r1) = step(hi, lo >> 64);
        let (q0, r0) = step(r1, lo & u64::MAX as u128);
        return Some(((q1 << 64) | q0, r0));
    }
    let (mut rem, mut q) = (hi, 0u128);
    for i in (0..128).rev() {
        let carry = rem >> 127;
        rem = (rem << 1) | ((lo >> i) & 1);
        q <<= 1;
        if carry == 1 || rem >= d {
            rem = rem.wrapping_sub(d);
            q |= 1;
        }
    }
    Some((q, rem))
}

/// Ordering that treats numbers within [`EPSILON`] as equal.
pub fn cmp(a: i128, b: i128) -> core::cmp::Ordering {
    match a.checked_sub(b) {
        Some(d) if d.unsigned_abs() < EPSILON as u128 => core::cmp::Ordering::Equal,
        _ => a.cmp(&b),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rounding {
    /// Half away from zero, as `ROUND` does.
    Nearest,
    /// Towards zero, as `ROUNDDOWN` does.
    Down,
    /// Away from zero, as `ROUNDUP` does.
    Up,
    /// Towards negative infinity, as `INT` does.
    Floor,
}

/// Rounds to a whole multiple of `unit`.
pub fn round_to(x: i128, unit: i128, mode: Rounding) -> Option<i128> {
    if unit <= 0 {
        return None;
    }
    // Arithmetic dust must not turn 2.999999999999999999 into 2.
    let nearest = {
        let q = x.div_euclid(unit);
        let r = x.rem_euclid(unit);
        let up = if x >= 0 { r >= unit - r } else { r > unit - r };
        (q + up as i128).checked_mul(unit)?
    };
    let dust = EPSILON.min(unit / 2);
    if mode == Rounding::Nearest || (x - nearest).abs() < dust {
        return Some(nearest);
    }
    let floor = x.div_euclid(unit).checked_mul(unit)?;
    let up = floor.checked_add(unit);
    match mode {
        Rounding::Floor => Some(floor),
        Rounding::Down if x < 0 => up,
        Rounding::Down => Some(floor),
        Rounding::Up if x < 0 => Some(floor),
        Rounding::Up => up,
        Rounding::Nearest => unreachable!(),
    }
}

/// Rounds to `digits` decimal places; negative digits round to tens, hundreds…
pub fn round_digits(x: i128, digits: i32, mode: Rounding) -> Option<i128> {
    if digits >= 18 {
        return Some(x);
    }
    let unit = 10i128.checked_pow(u32::try_from(18 - digits).ok()?)?;
    round_to(x, unit, mode)
}

pub fn from_int(n: i64) -> i128 {
    n as i128 * ONE
}

/// The whole number `x` is (within dust), if it is one that fits `i64`.
pub fn to_int(x: i128) -> Option<i64> {
    let n = round_to(x, ONE, Rounding::Nearest)?;
    ((x - n).abs() < EPSILON)
        .then(|| i64::try_from(n / ONE).ok())
        .flatten()
}

pub fn pow(base: i128, exponent: i128) -> Option<i128> {
    if let Some(n) = to_int(exponent) {
        return pow_int(base, n);
    }
    if base == 0 {
        return (exponent > 0).then_some(0);
    }
    exp(mul(exponent, ln(base)?)?)
}

fn pow_int(base: i128, n: i64) -> Option<i128> {
    if base == 0 && n <= 0 {
        return None;
    }
    let (mut result, mut square, mut left) = (ONE, base, n.unsigned_abs());
    while left > 0 {
        if left & 1 == 1 {
            result = mul(result, square)?;
        }
        left >>= 1;
        if left > 0 {
            square = mul(square, square)?;
        }
    }
    if n < 0 {
        div(ONE, result)
    } else {
        Some(result)
    }
}

pub fn ln(x: i128) -> Option<i128> {
    if x <= 0 {
        return None;
    }
    // x = m * 2^k with m in [1, 2), then ln m = 2 * atanh((m-1)/(m+1)).
    let (mut m, mut k) = (x, 0i128);
    while m >= 2 * ONE {
        m = (m + 1) >> 1;
        k += 1;
    }
    while m < ONE {
        m <<= 1;
        k -= 1;
    }
    let z = div(m - ONE, m + ONE)?;
    let z2 = mul(z, z)?;
    let (mut term, mut sum, mut n) = (z, 0i128, 1i128);
    while term != 0 {
        sum += term / n;
        term = mul(term, z2)?;
        n += 2;
    }
    (2 * sum).checked_add(k * LN2)
}

pub fn exp(x: i128) -> Option<i128> {
    let k = round_to(div(x, LN2)?, ONE, Rounding::Nearest)? / ONE;
    let r = x - k * LN2;
    let (mut term, mut sum, mut n) = (ONE, 0i128, 1i128);
    while term != 0 {
        sum += term;
        term = mul(term, r)? / n;
        n += 1;
    }
    match u32::try_from(k) {
        Ok(k) if k < 100 => sum.checked_mul(1i128.checked_shl(k)?),
        Ok(_) => None,
        Err(_) if k > -127 => Some(sum >> (-k) as u32),
        Err(_) => Some(0),
    }
}

pub fn sqrt(x: i128) -> Option<i128> {
    if x < 0 {
        return None;
    }
    if x == 0 {
        return Some(0);
    }
    // Newton's method from above; it stops as soon as it stops falling.
    let mut guess = ONE.max(x);
    loop {
        let next = (guess + div(x, guess)?) / 2;
        if next >= guess {
            return Some(guess);
        }
        guess = next;
    }
}

/// Reads `1234.5`, `.5`, `1e6` or `2.5E-3`.
pub fn parse(text: &str) -> Option<i128> {
    let (body, exponent) = match text.find(['e', 'E']) {
        Some(i) => (&text[..i], text[i + 1..].parse::<i32>().ok()?),
        None => (text, 0),
    };
    let (mut digits, mut places, mut seen_dot, mut any) = (0i128, 0i32, false, false);
    for c in body.chars() {
        match c {
            '0'..='9' => {
                any = true;
                // Excel keeps 15 to 17 significant digits; extra ones are noise.
                if digits < 10i128.pow(34) {
                    digits = digits * 10 + (c as u8 - b'0') as i128;
                    places += seen_dot as i32;
                } else if !seen_dot {
                    return None;
                }
            }
            '.' if !seen_dot => seen_dot = true,
            _ => return None,
        }
    }
    if !any {
        return None;
    }
    let shift = 18i32.checked_add(exponent)?.checked_sub(places)?;
    if shift >= 0 {
        digits.checked_mul(10i128.checked_pow(shift as u32)?)
    } else {
        match 10i128.checked_pow(shift.unsigned_abs()) {
            Some(d) => mul_div(digits, 1, d),
            None => Some(0),
        }
    }
}
