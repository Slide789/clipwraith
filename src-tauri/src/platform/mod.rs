//! Operating-system integration. Windows is the only real target; other
//! platforms get inert fallbacks so the crate still compiles for tooling.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod fallback;
#[cfg(not(windows))]
pub use self::fallback::*;
