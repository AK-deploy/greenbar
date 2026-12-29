//! Cell addresses. A position packs sheet, row and column into one `u32`, in
//! reading order, so sorting positions sorts cells top to bottom.

use alloc::string::String;

pub type Pos = u32;

pub const MAX_SHEETS: u32 = 1 << 6;
pub const MAX_ROWS: u32 = 1 << 16;
pub const MAX_COLS: u32 = 1 << 10;

/// Packs a zero-based sheet, row and column.
pub fn pos(sheet: u32, row: u32, col: u32) -> Option<Pos> {
    (sheet < MAX_SHEETS && row < MAX_ROWS && col < MAX_COLS)
        .then_some((sheet << 26) | (row << 10) | col)
}

/// The zero-based `(sheet, row, column)` of a position.
pub fn split(pos: Pos) -> (u32, u32, u32) {
    (pos >> 26, (pos >> 10) & 0xffff, pos & 0x3ff)
}

/// Reads a column name: `A` is 0, `AB` is 27.
pub fn parse_col(name: &str) -> Option<u32> {
    if name.is_empty() || name.len() > 2 {
        return None;
    }
    name.bytes()
        .try_fold(0u32, |col, c| {
            c.is_ascii_alphabetic()
                .then(|| col * 26 + (c.to_ascii_uppercase() - b'A') as u32 + 1)
        })
        .map(|n| n - 1)
}

/// Reads `B7` as zero-based `(row, column)`.
pub fn parse_a1(name: &str) -> Option<(u32, u32)> {
    let digits = name.find(|c: char| c.is_ascii_digit())?;
    let col = parse_col(&name[..digits])?;
    let row = name[digits..].parse::<u32>().ok()?.checked_sub(1)?;
    (row < MAX_ROWS && col < MAX_COLS).then_some((row, col))
}

/// Writes the address within its sheet, such as `B7`.
pub fn to_a1(pos: Pos) -> String {
    let (_, row, mut col) = split(pos);
    let mut name = String::new();
    loop {
        name.insert(0, (b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    let mut digits = [0u8; 10];
    let (mut n, mut i) = (row + 1, digits.len());
    while n > 0 {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    name.extend(digits[i..].iter().map(|d| *d as char));
    name
}
