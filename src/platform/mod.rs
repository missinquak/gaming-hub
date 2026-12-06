//! Everything that differs between Android and the desktop test build.
//!
//! Both back-ends expose the same free functions, so the rest of the app never
//! needs `cfg` attributes.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(not(target_os = "android"))]
mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop::*;
