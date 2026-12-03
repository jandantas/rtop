pub mod cpu;
pub mod disk;
pub mod gpu;
pub mod memory;
pub mod network;
pub mod process;
pub mod sampler;

use std::fs;
use std::io::Read;
use std::path::Path;

pub use sampler::{Sampler, SamplerController};

/// Clears `buf` and reads the entire file at `path` into it, reusing its capacity.
pub(crate) fn read_file_into(path: impl AsRef<Path>, buf: &mut String) -> bool {
    buf.clear();
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    file.read_to_string(buf).is_ok()
}

/// Clears `buf` and reads the entire file at `path` into it as raw bytes, reusing its capacity.
pub(crate) fn read_bytes_into(path: impl AsRef<Path>, buf: &mut Vec<u8>) -> bool {
    buf.clear();
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    file.read_to_end(buf).is_ok()
}

/// Appends a sample to a fixed-capacity history vector, shifting older entries left.
pub(crate) fn push_history(history: &mut Vec<f64>, value: f64) {
    let safe = if value.is_finite() { value } else { 0.0 };
    if history.is_empty() {
        history.push(safe);
    } else {
        history.rotate_left(1);
        if let Some(last) = history.last_mut() {
            *last = safe;
        }
    }
}
