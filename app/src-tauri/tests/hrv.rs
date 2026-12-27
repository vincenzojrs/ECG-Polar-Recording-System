use polarpap::hrv::{Beat, HrvWindow, Variability, WindowAccumulator};

const RECEIPT: i64 = 1_790_000_000_000_000_000;

fn beat(ns: i64, raw: u16, accepted: bool, segment: u32) -> Beat {
    Beat {
        ns,
        raw,
        accepted,
        segment,
    }
}

fn near(value: Option<f64>, expected: f64) {
    assert!(
        value.is_some_and(|v| (v - expected).abs() < 0.00001),
        "{value:?} != {expected}"
    );
}

fn three() -> [Beat; 3] {
    let mut t = 0;
    [1024_u16, 896, 1152].map(|raw| {
        t += i64::from(raw) * 1_000_000_000 / 1024;
        beat(t, raw, true, 1)
    })
}

#[test]
fn formule() {
    let v = Variability::compute(&three(), false);
    near(v.mean, 1000.0);
    near(v.sd, 125.0);
    near(v.rmssd, ((125.0 * 125.0 + 250.0 * 250.0) / 2.0_f64).sqrt());
    near(v.pnn50, 100.0);
    assert_eq!(Variability::compute(&three()[..1], false).sd, None);
    let exact50 = [
        beat(1_000_000_000, 1024, true, 1),
        beat(2_062_500_000, 1088, true, 1),
    ];
    near(Variability::compute(&exact50, false).pnn50, 100.0);
}

#[test]
fn nessuna_coppia_attraverso_scarti_e_buchi() {
    let [a, b, c] = three();
    let rejected = [a, beat(b.ns, 896, false, 1), c];
    assert_eq!(Variability::compute(&rejected, true).pairs, 0);
    let reconnected = [a, beat(b.ns, 896, true, 2)];
    assert_eq!(Variability::compute(&reconnected, false).pairs, 0);
    let delayed = [a, beat(b.ns + 10_000_000_000, 896, true, 1)];
    assert_eq!(Variability::compute(&delayed, false).pairs, 0);
}

#[test]
fn finestre_di_cinque_minuti() {
    let mut accumulator = WindowAccumulator::new(RECEIPT);
    for i in 1..300 {
        accumulator.append(beat(RECEIPT + i * 1_000_000_000, 1024, true, 1));
    }
    let completed = accumulator.advance(RECEIPT + 300_000_000_000);
    assert_eq!(completed.len(), 1);
    assert!(completed[0].usable());
    assert_eq!(completed[0].beats.len(), 299);
    near(completed[0].screened().rmssd, 0.0);
    let empty = accumulator.advance(RECEIPT + 900_000_000_000);
    assert_eq!(empty.len(), 2);
    assert!(empty.iter().all(|w| !w.usable()));
    let partial = HrvWindow {
        start_ns: RECEIPT,
        end_ns: RECEIPT + 299_000_000_000,
        beats: completed[0].beats.clone(),
        complete: false,
    };
    assert!(!partial.usable());
}

#[test]
fn memoria_limitata_a_una_finestra_in_24_ore() {
    let mut long = WindowAccumulator::new(RECEIPT);
    let (mut windows, mut peak) = (0, 0);
    for i in 1..=86_400 {
        windows += long
            .append(beat(RECEIPT + i * 1_000_000_000, 1024, true, 1))
            .len();
        peak = peak.max(long.len());
    }
    assert_eq!(windows, 288);
    assert!(peak <= 300);
}

#[test]
fn soglie_della_finestra_utilizzabile() {
    let window = |beats: usize, accepted: usize| HrvWindow {
        start_ns: 0,
        end_ns: 300_000_000_000,
        beats: (0..beats)
            .map(|i| beat(i as i64, 1024, i < accepted, 1))
            .collect(),
        complete: true,
    };
    // Copertura: 270 battiti da un secondo sono il 90% di cinque minuti.
    assert!(window(270, 270).usable());
    assert!(!window(269, 269).usable());
    // Quota accettata: 285 su 300 è il 95%.
    assert!(window(300, 285).usable());
    assert!(!window(300, 284).usable());
}
