/// The system's secure randomness.
#[cfg(not(target_arch = "wasm32"))]
pub fn system(bytes: &mut [u8]) {
    // Without it nothing can be encrypted, and going on would give keys away.
    getrandom::fill(bytes).expect("the system has a secure random generator");
}

#[cfg(target_arch = "wasm32")]
pub use crate::ffi::browser as system;
