//! A small crate with known defects, to capture the output of rustfmt and clippy.

pub fn first(values: &Vec<i32>) -> i32 {
    return values[0];
}

pub fn is_zero(n: i32) -> bool {
    if n == 0 { true } else { false }
}

pub fn unused() {
    let x = 5;
}
pub mod fmt;
