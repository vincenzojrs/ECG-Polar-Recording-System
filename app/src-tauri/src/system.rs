//! Ciò che dipende dal computer: orologio monotono e blocco dello stop.

#[cfg(target_os = "macos")]
pub const CLOCK_SOURCE: &str = "mach_continuous_time_in_nanoseconds_including_sleep";
#[cfg(not(target_os = "macos"))]
pub const CLOCK_SOURCE: &str = "rust_std_instant_in_nanoseconds";
