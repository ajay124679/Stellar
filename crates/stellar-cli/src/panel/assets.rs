//! Panel assets, embedded at compile time so the binary is self-contained.

pub fn get(_path: &str) -> Option<(&'static str, &'static [u8])> {
    None
}
