//! The engine for a web page: plain functions over byte buffers.
//!
//! Every call takes one input buffer from [`alloc`] and returns a pointer to
//! `[length: u32 LE][bytes]`, which the page reads and hands to [`release`].
//! Numbers inside buffers are big-endian, like the program format.

use greenbar_engine::{compile, Fault, Program, Value};

/// Gives the page a buffer of `len` bytes to fill.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}

/// Takes back a buffer of `len` bytes made by [`alloc`].
///
/// # Safety
/// `ptr` and `len` must come from one `alloc` call that was not released yet.
#[no_mangle]
pub unsafe extern "C" fn release(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// In: tabs, then cells. Out: `1` and a program, or `0`, a cell and a reason.
///
/// # Safety
/// `ptr` and `len` must describe a filled buffer from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn build(ptr: *const u8, len: usize) -> *mut u8 {
    let mut r = Input(std::slice::from_raw_parts(ptr, len));
    let tabs: Vec<&str> = (0..r.u16()).map(|_| r.text()).collect();
    let cells: Vec<(u32, &str)> = (0..r.u16()).map(|_| (r.u32(), r.text())).collect();
    let mut out = Vec::new();
    match compile(&cells, &tabs) {
        Ok(program) => {
            out.push(1);
            out.extend(program);
        }
        Err(e) => {
            out.push(0);
            out.extend(e.pos.to_be_bytes());
            out.extend(e.problem.to_string().bytes());
        }
    }
    give(out)
}

/// In: time, inputs, program. Out: every cell's value.
///
/// # Safety
/// `ptr` and `len` must describe a filled buffer from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn run(ptr: *const u8, len: usize) -> *mut u8 {
    let mut r = Input(std::slice::from_raw_parts(ptr, len));
    let now = r.u64();
    let inputs = r.inputs();
    let program = Program::load(r.0).expect("program");
    let mut out = Vec::new();
    for (pos, value) in program.run(&inputs, now).iter() {
        out.extend(pos.to_be_bytes());
        write(&mut out, value);
    }
    give(out)
}

/// In: time, inputs, the cell to vary, its amounts, the cells to watch, program.
/// Out: the watched cells' values, one row per amount.
///
/// # Safety
/// `ptr` and `len` must describe a filled buffer from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn sweep(ptr: *const u8, len: usize) -> *mut u8 {
    let mut r = Input(std::slice::from_raw_parts(ptr, len));
    let now = r.u64();
    let mut inputs = r.inputs();
    let vary = r.u32();
    let amounts: Vec<i128> = (0..r.u32()).map(|_| r.i128()).collect();
    let watched: Vec<u32> = (0..r.u16()).map(|_| r.u32()).collect();
    let program = Program::load(r.0).expect("program");
    let mut out = Vec::new();
    inputs.push((vary, 0));
    for amount in amounts {
        inputs.last_mut().unwrap().1 = amount;
        let answers = program.run(&inputs, now);
        for cell in &watched {
            write(&mut out, answers.get(*cell));
        }
    }
    give(out)
}

/// In: a cell, program. Out: the cells its formula reads.
///
/// # Safety
/// `ptr` and `len` must describe a filled buffer from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn reads(ptr: *const u8, len: usize) -> *mut u8 {
    let mut r = Input(std::slice::from_raw_parts(ptr, len));
    let pos = r.u32();
    let program = Program::load(r.0).expect("program");
    give(
        program
            .reads(pos)
            .iter()
            .flat_map(|p| p.to_be_bytes())
            .collect(),
    )
}

fn write(out: &mut Vec<u8>, value: Value) {
    match value {
        Value::Empty => out.push(0),
        Value::Num(n) => {
            out.push(1);
            out.extend(n.to_be_bytes());
        }
        Value::Bool(b) => out.extend([2, b as u8]),
        Value::Text(t) => {
            out.push(3);
            out.extend((t.len() as u16).to_be_bytes());
            out.extend(t.bytes());
        }
        Value::Fault(f) => out.extend([4, f as u8]),
    }
}

const _: () = assert!(Fault::NA as u8 == 4, "the page lists faults in this order");

fn give(bytes: Vec<u8>) -> *mut u8 {
    let mut out = Vec::with_capacity(bytes.len() + 4);
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
    Box::leak(out.into_boxed_slice()).as_mut_ptr()
}

/// The page always sends whole buffers, so running short is a bug and may panic.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        head
    }

    fn u16(&mut self) -> u16 {
        u16::from_be_bytes(self.take(2).try_into().unwrap())
    }

    fn u32(&mut self) -> u32 {
        u32::from_be_bytes(self.take(4).try_into().unwrap())
    }

    fn u64(&mut self) -> u64 {
        u64::from_be_bytes(self.take(8).try_into().unwrap())
    }

    fn i128(&mut self) -> i128 {
        i128::from_be_bytes(self.take(16).try_into().unwrap())
    }

    fn text(&mut self) -> &'a str {
        let n = self.u16() as usize;
        std::str::from_utf8(self.take(n)).expect("utf-8")
    }

    fn inputs(&mut self) -> Vec<(u32, i128)> {
        (0..self.u16()).map(|_| (self.u32(), self.i128())).collect()
    }
}
