//! Excel's calendar: a date is a count of days, with 45658 for 1 January 2025.
//!
//! Excel believes 1900 had a 29 February. Day 1 is therefore 1 January 1900, and
//! the first 59 days sit one place off; both conversions below know it.

/// 1 March 1900, the first day after the one that never was.
const AFTER_THE_GAP: i64 = 61;
/// 1 January 1970 in Excel's day count.
const UNIX_EPOCH: i64 = 25_569;
const SECONDS_PER_DAY: i128 = 86_400;

/// A Unix timestamp as an Excel date-time.
pub fn from_unix(seconds: u64) -> i128 {
    UNIX_EPOCH as i128 * crate::num::ONE + seconds as i128 * crate::num::ONE / SECONDS_PER_DAY
}

/// Day number of a civil date. Months outside 1..=12 roll over, as in Excel.
pub fn from_civil(year: i64, month: i64, day: i64) -> i64 {
    let month0 = year * 12 + month - 1;
    let (year, month) = (month0.div_euclid(12), month0.rem_euclid(12) + 1);
    // Howard Hinnant's days_from_civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let serial = era * 146_097 + doe - 719_468 + UNIX_EPOCH + day - 1;
    serial - (serial < AFTER_THE_GAP) as i64
}

/// `(year, month, day)` of a day number.
pub fn to_civil(serial: i64) -> (i64, i64, i64) {
    let serial = match serial {
        0 => return (1900, 1, 0),
        60 => return (1900, 2, 29),
        s => s + (s < AFTER_THE_GAP) as i64,
    };
    let z = serial - UNIX_EPOCH + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    (year, month, doy - (153 * mp + 2) / 5 + 1)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    from_civil(year, month + 1, 1) - from_civil(year, month, 1)
}

/// The same day `months` later, held back to the end of a shorter month.
pub fn add_months(serial: i64, months: i64) -> i64 {
    let (y, m, d) = to_civil(serial);
    let first = from_civil(y, m + months, 1);
    let (ny, nm, _) = to_civil(first);
    first + d.min(days_in_month(ny, nm)) - 1
}

/// The last day of the month `months` later.
pub fn end_of_month(serial: i64, months: i64) -> i64 {
    let (y, m, _) = to_civil(serial);
    from_civil(y, m + months + 1, 1) - 1
}

/// Whole months from `start` to `end`.
pub fn months_between(start: i64, end: i64) -> i64 {
    let (y1, m1, d1) = to_civil(start);
    let (y2, m2, d2) = to_civil(end);
    (y2 - y1) * 12 + m2 - m1 - (d2 < d1) as i64
}
