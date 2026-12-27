//! Ciò che dipende dal computer: orologio monotono e blocco dello stop.

use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "macos")]
pub const CLOCK_SOURCE: &str = "mach_continuous_time_in_nanoseconds_including_sleep";
#[cfg(not(target_os = "macos"))]
pub const CLOCK_SOURCE: &str = "rust_std_instant_in_nanoseconds";

/// Ora di sistema, che può saltare.
pub fn wall_ns() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i64)
}

/// Comprende il tempo di stop, come `mach_continuous_time`; `Instant` su macOS no.
#[cfg(target_os = "macos")]
fn monotonic_ns() -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: il puntatore è valido e CLOCK_MONOTONIC_RAW esiste su ogni macOS supportato.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, &mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

#[cfg(not(target_os = "macos"))]
fn monotonic_ns() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_nanos() as u64
}

/// Ora ancorata una volta sola: i cambi dell'ora di sistema non riscrivono i dati.
#[derive(Clone, Copy)]
pub struct Clock {
    anchor_unix_ns: i64,
    anchor_uptime_ns: u64,
}

impl Clock {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            anchor_unix_ns: wall_ns(),
            anchor_uptime_ns: monotonic_ns(),
        }
    }

    pub fn now(&self) -> i64 {
        self.anchor_unix_ns + (monotonic_ns() - self.anchor_uptime_ns) as i64
    }

    pub fn uptime(&self) -> u64 {
        monotonic_ns()
    }

    pub fn anchor_unix_ns(&self) -> i64 {
        self.anchor_unix_ns
    }

    pub fn anchor_uptime_ns(&self) -> u64 {
        self.anchor_uptime_ns
    }
}

#[cfg(target_os = "macos")]
pub fn os_version() -> String {
    objc2_foundation::NSProcessInfo::processInfo()
        .operatingSystemVersionString()
        .to_string()
}

#[cfg(not(target_os = "macos"))]
pub fn os_version() -> String {
    std::env::consts::OS.into()
}

/// Finché esiste, il computer non va in stop da solo. Si rilascia con `Drop`.
#[cfg(target_os = "macos")]
pub struct Awake(Option<Box<dyn FnOnce()>>);

// SAFETY: NSProcessInfo e i suoi token di attività si possono usare da qualsiasi thread.
#[cfg(target_os = "macos")]
unsafe impl Send for Awake {}

#[cfg(target_os = "macos")]
impl Awake {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        use objc2_foundation::{ns_string, NSActivityOptions, NSProcessInfo};
        let process = NSProcessInfo::processInfo();
        let token = process.beginActivityWithOptions_reason(
            NSActivityOptions::IdleSystemSleepDisabled | NSActivityOptions::UserInitiated,
            ns_string!("Recording Polar H10 ECG and RR"),
        );
        // SAFETY: il token è quello restituito da beginActivity, chiuso una sola volta.
        Self(Some(Box::new(move || unsafe {
            process.endActivity(&token)
        })))
    }
}

#[cfg(target_os = "macos")]
impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(end) = self.0.take() {
            end();
        }
    }
}

/// Su Windows la richiesta vale per il thread che la fa: ne serve uno dedicato.
#[cfg(windows)]
pub struct Awake(#[allow(dead_code)] std::sync::mpsc::Sender<()>);

#[cfg(windows)]
impl Awake {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
        };
        let (keep, released) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            // SAFETY: nessun puntatore; cambia solo lo stato di questo thread.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
            // Torna quando `keep` viene lasciato cadere.
            let _ = released.recv();
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        });
        Self(keep)
    }
}

/// Altri sistemi: non supportati, nessun blocco.
#[cfg(not(any(target_os = "macos", windows)))]
pub struct Awake;

#[cfg(not(any(target_os = "macos", windows)))]
impl Awake {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self
    }
}
