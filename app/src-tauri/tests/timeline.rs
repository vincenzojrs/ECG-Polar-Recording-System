use polarpap::signal::EcgFrame;
use polarpap::timeline::{EcgTimeline, RrScreen, RrTimeline};

const RECEIPT: i64 = 1_790_000_000_000_000_000;
const SENSOR: i64 = 600_000_000_000_000_000;

fn frame(last_sensor_ns: i64, n: usize) -> EcgFrame {
    EcgFrame {
        last_sensor_ns,
        microvolts: vec![0; n],
    }
}

#[test]
fn rr_in_ordine_e_ancorati_all_arrivo() {
    let mut rr = RrTimeline::default();
    let (times, reanchored) = rr.map(&[1024, 1024], RECEIPT);
    assert_eq!(times, [RECEIPT - 1_000_000_000, RECEIPT]);
    assert!(!reanchored);
    // Piccole differenze di arrivo non spostano la somma degli intervalli.
    assert_eq!(
        rr.map(&[1024], RECEIPT + 1_100_000_000),
        (vec![RECEIPT + 1_000_000_000], false)
    );
    // Dopo una perdita si riancora, senza unire i due tratti, solo se il ritardo dura 5 s.
    assert_eq!(
        rr.map(&[1024], RECEIPT + 8_000_000_000),
        (vec![RECEIPT + 2_000_000_000], false)
    );
    assert_eq!(
        rr.map(&[1024], RECEIPT + 13_000_000_000),
        (vec![RECEIPT + 13_000_000_000], true)
    );
    assert!(rr.map(&[], RECEIPT + 14_000_000_000).0.is_empty());
}

const S: i64 = 1_000_000_000;
const MS: i64 = 1_000_000;

/// Un battito di un secondo (1024/1024) arrivato `ms` dopo il primo: orario in ms e riaggancio.
fn beat(rr: &mut RrTimeline, ms: i64) -> (i64, bool) {
    let (times, reanchored) = rr.map(&[1024], RECEIPT + ms * MS);
    ((times[0] - RECEIPT) / MS, reanchored)
}

#[test]
fn raffica_dopo_un_blocco_non_torna_indietro() {
    let mut rr = RrTimeline::default();
    for i in 0..40 {
        // Blocco di 20 s: i battiti dal 10 al 29 arrivano tutti insieme.
        let arrival = if (10..30).contains(&i) {
            30_000 + (i - 10)
        } else {
            i * 1000
        };
        assert_eq!(beat(&mut rr, arrival), (i * 1000, false), "battito {i}");
    }
}

#[test]
fn battiti_persi_riaggancia_dopo_5_secondi() {
    let mut rr = RrTimeline::default();
    for i in 0..=10 {
        beat(&mut rr, i * 1000);
    }
    // Persi i battiti dall'11 al 30.
    for i in 31..36 {
        assert_eq!(beat(&mut rr, i * 1000), ((i - 20) * 1000, false));
    }
    assert_eq!(beat(&mut rr, 36_000), (36_000, true));
    for i in 37..45 {
        assert_eq!(beat(&mut rr, i * 1000), (i * 1000, false));
    }
}

#[test]
fn ritardi_separati_non_si_sommano() {
    let mut rr = RrTimeline::default();
    beat(&mut rr, 0);
    assert_eq!(beat(&mut rr, 3000), (1000, false));
    // Puntuale (ritardo di 1,5 s): il conteggio riparte.
    assert_eq!(beat(&mut rr, 3500), (2000, false));
    assert_eq!(beat(&mut rr, 8500), (3000, false));
    assert_eq!(beat(&mut rr, 13_499), (4000, false));
    assert_eq!(beat(&mut rr, 13_500), (13_500, true));
}

#[test]
fn anticipo_recuperato_senza_tornare_indietro() {
    let mut rr = RrTimeline::default();
    let mut previous = rr.map(&[1024], RECEIPT).0[0];
    // Quattro battiti dopo un solo secondo: anticipo di 3 s.
    let (mut times, mut reanchored) = rr.map(&[1024; 4], RECEIPT + S);
    for k in 2..=200 {
        assert!(!reanchored);
        for &time in &times {
            let step = time - previous;
            assert!((980 * MS..=S).contains(&step), "intervallo {step}");
            previous = time;
        }
        (times, reanchored) = rr.map(&[1024], RECEIPT + k * S);
    }
    // Alla fine l'anticipo è entro la soglia e gli intervalli tornano quelli veri.
    let ahead = times[0] - (RECEIPT + 200 * S);
    assert!((1480 * MS..=1500 * MS).contains(&ahead), "anticipo {ahead}");
    assert_eq!(times[0] - previous, S);
}

#[test]
fn dopo_azzeramento_segue_l_ultimo_battito() {
    let mut rr = RrTimeline::default();
    beat(&mut rr, 0);
    rr.reset();
    assert_eq!(beat(&mut rr, 200), (1000, false));
    rr.reset();
    assert_eq!(beat(&mut rr, 60_000), (60_000, false));
}

#[test]
fn ecg_ancorato_congelato_e_senza_stiramenti() {
    let mut timeline = EcgTimeline::default();
    let first = timeline.map(&frame(SENSOR, 3), RECEIPT, false);
    assert_eq!(first.unix.last(), Some(&RECEIPT));
    assert!(first.sensor[1] - first.sensor[0] >= 7_692_307);
    let second = timeline.map(&frame(SENSOR + 23_076_923, 3), RECEIPT + 100_000_000, true);
    assert_eq!(second.unix.last(), Some(&(RECEIPT + 23_076_923)));
    let gap = timeline.map(
        &frame(SENSOR + 2_000_000_000, 3),
        RECEIPT + 2_100_000_000,
        true,
    );
    assert_eq!(gap.issue, Some("ecg_gap_or_clock_discontinuity"));
    assert!(gap.sensor[1] - gap.sensor[0] < 8_000_000);
    let reset = timeline.map(&frame(100_000_000, 1), RECEIPT + 3_000_000_000, true);
    assert_eq!(reset.issue, Some("sensor_clock_reset"));
    assert_eq!(reset.unix.last(), Some(&(RECEIPT + 3_000_000_000)));
    assert_eq!(timeline.calibration_frames(), 4);
}

#[test]
fn ecg_di_12_ore_senza_buchi_ne_errore_accumulato() {
    let mut timeline = EcgTimeline::default();
    let mut samples = 0;
    for i in 1..=77_000_i64 {
        let end = SENSOR + ((i * 73) as f64 / 130.0 * 1e9).round() as i64;
        let mapped = timeline.map(&frame(end, 73), RECEIPT + (end - SENSOR), true);
        assert_eq!(mapped.issue, None);
        samples += mapped.unix.len();
    }
    assert_eq!(samples, 5_621_000);
}

#[test]
fn filtro_rr() {
    let mut screen = RrScreen::default();
    assert_eq!(
        screen.classify(100, Some(true)),
        (false, "outside_300_2000ms")
    );
    assert_eq!(
        screen.classify(1024, Some(false)),
        (false, "no_sensor_contact")
    );
    for _ in 0..8 {
        assert_eq!(
            screen.classify(1024, Some(true)),
            (true, "candidate_only_not_verified_NN")
        );
    }
    assert_eq!(
        screen.classify(1600, Some(true)),
        (false, "over_20pct_recent_median")
    );
}

#[test]
fn filtro_rr_al_limite_del_venti_per_cento() {
    // Mediana di 1250 ms (1280/1024 s): il limite è 1500 ms, cioè 1536.
    let check = |raw| {
        let mut screen = RrScreen::default();
        for _ in 0..5 {
            screen.classify(1280, None);
        }
        screen.classify(raw, None).0
    };
    assert!(check(1536));
    assert!(!check(1537));
    assert!(check(1024));
    assert!(!check(1023));
}

#[test]
fn buco_ecg_al_limite_del_venti_per_cento() {
    // 13 campioni a 130 Hz durano 100 ms.
    let issue = |span: i64| {
        let mut timeline = EcgTimeline::default();
        timeline.map(&frame(SENSOR, 13), RECEIPT, false);
        timeline
            .map(&frame(SENSOR + span, 13), RECEIPT + span, false)
            .issue
    };
    assert_eq!(issue(119_999_000), None);
    assert_eq!(issue(80_001_000), None);
    assert_eq!(issue(120_001_000), Some("ecg_gap_or_clock_discontinuity"));
    assert_eq!(issue(79_999_000), Some("ecg_gap_or_clock_discontinuity"));
}
