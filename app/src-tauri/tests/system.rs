use polarpap::system::{wall_ns, Clock};
use std::time::Duration;

#[test]
fn orologio_ancorato_e_monotono() {
    let clock = Clock::new();
    let (now, uptime) = (clock.now(), clock.uptime());
    assert!((now - wall_ns()).abs() < 1_000_000_000);
    std::thread::sleep(Duration::from_millis(50));
    assert!(clock.now() - now >= 49_000_000);
    assert!(clock.uptime() - uptime >= 49_000_000);
    // L'ora è l'ancora più il tempo passato sull'orologio monotono.
    let drift =
        clock.now() - clock.anchor_unix_ns() - (clock.uptime() - clock.anchor_uptime_ns()) as i64;
    assert!(drift.abs() < 1_000_000);
}

#[cfg(target_os = "macos")]
#[test]
fn blocco_dello_stop_finche_serve() {
    use polarpap::system::{os_version, Awake};

    let held = || {
        let output = std::process::Command::new("pmset")
            .args(["-g", "assertions"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let own = format!("pid {}(", std::process::id());
        text.lines()
            .any(|l| l.contains(&own) && l.contains("PreventUserIdleSystemSleep"))
    };
    let awake = Awake::new();
    std::thread::sleep(Duration::from_millis(200));
    assert!(held());
    drop(awake);
    std::thread::sleep(Duration::from_millis(200));
    assert!(!held());
    assert!(os_version().starts_with("Version "));
}

#[test]
fn dati_del_computer_per_la_sessione() {
    let clock = Clock::new();
    let info = polarpap::session::SessionInfo::current("synthetic".into(), &clock);
    assert_eq!(info.app_version, "2.0.0");
    assert!(info.time_zone == "UTC" || info.time_zone.contains('/'));
    assert_ne!(info.time_zone, "Etc/Unknown");
    assert!(info.utc_offset_s.abs() <= 14 * 3600);
    assert_eq!(info.clock_anchor_unix_ns, clock.anchor_unix_ns());
    assert_eq!(info.clock_anchor_uptime_ns, clock.anchor_uptime_ns());
    assert!(!info.synthetic);
}
