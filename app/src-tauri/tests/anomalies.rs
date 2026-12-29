//! Anomalie proposte su dati sintetici: la regola, le decisioni e i file.

mod common;

use common::{info, TempDir};
use polarpap::anomalies::{find, Proposal, Signal};
use polarpap::night::Night;
use polarpap::session::{SessionWriter, Stream};
use polarpap::sessions::scan;
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000_000_000_000;

/// L'istante a `second` secondi dall'inizio.
fn at(second: i64) -> i64 {
    START + second * SECOND
}

/// Una sessione completata, lunga `seconds`, con le righe scritte da `fill`.
fn session(parent: &Path, seconds: i64, fill: impl FnOnce(&mut SessionWriter)) -> PathBuf {
    let mut w = SessionWriter::new(parent, START, "Polar H10 finta", &info()).unwrap();
    fill(&mut w);
    w.finish(at(seconds), "completed").unwrap();
    w.directory().to_path_buf()
}

fn hr(w: &mut SessionWriter, second: i64, bpm: f64, segment: u32) {
    let ns = at(second);
    let fields = [
        &ns.to_string(),
        "",
        &bpm.to_string(),
        "true",
        &segment.to_string(),
        "test",
    ];
    w.row(Stream::Hr, ns, &fields).unwrap();
}

fn rr(w: &mut SessionWriter, second: i64, ms: f64, accepted: bool) {
    let ns = at(second);
    let fields = [
        &ns.to_string(),
        "",
        "1024",
        &ms.to_string(),
        "60",
        "",
        "true",
        &accepted.to_string(),
        "test",
        "1",
        "test",
    ];
    w.row(Stream::Rr, ns, &fields).unwrap();
}

/// La finestra numero `index` di 5 minuti, con il suo RMSSD filtrato.
fn hrv(w: &mut SessionWriter, index: i64, rmssd: f64, usable: bool) {
    let (start, end) = (at(index * 300), at((index + 1) * 300));
    let (start_text, end_text, value) = (start.to_string(), end.to_string(), rmssd.to_string());
    let usable = usable.to_string();
    let fields = [
        &start_text,
        "",
        &end_text,
        "300",
        "true",
        "300",
        "300",
        "1",
        "1",
        &usable,
        "1000",
        "60",
        "10",
        &value,
        "0",
        "299",
        "10",
        &value,
        "0",
        "299",
        "false",
    ];
    w.row(Stream::Hrv, end - 1, &fields).unwrap();
}

fn load(folder: &Path) -> Night {
    Night::load(scan(folder, None).unwrap().remove(0)).unwrap()
}

/// Le proposte di una sessione sintetica.
fn found(seconds: i64, fill: impl FnOnce(&mut SessionWriter)) -> Vec<Proposal> {
    let temp = TempDir::new();
    find(&load(&session(&temp.0, seconds, fill)))
}

fn proposal(signal: Signal, start: i64, end: Option<i64>, value: f64, median: f64) -> Proposal {
    Proposal {
        signal,
        start_ns: start,
        end_ns: end,
        value,
        median,
    }
}

/// Un battito al secondo per `seconds`, a 60 salvo dove dice `other`.
fn beats(w: &mut SessionWriter, seconds: i64, other: &[(i64, f64)]) {
    for second in 0..seconds {
        let bpm = other.iter().find(|o| o.0 == second).map_or(60.0, |o| o.1);
        hr(w, second, bpm, 1);
    }
}

#[test]
fn picco_di_battito_proposto() {
    let list = found(600, |w| {
        beats(
            w,
            600,
            &[(300, 80.0), (301, 82.0), (302, 81.0), (500, 40.0)],
        )
    });
    assert_eq!(
        list,
        [
            proposal(Signal::Hr, at(300), Some(at(302) + 1), 82.0, 60.0),
            proposal(Signal::Hr, at(500), None, 40.0, 60.0),
        ]
    );
}

#[test]
fn scarto_sotto_soglia_no() {
    let list = found(600, |w| {
        beats(w, 600, &[(100, 74.9), (300, 75.0), (500, 45.1)])
    });
    assert_eq!(list, [proposal(Signal::Hr, at(300), None, 75.0, 60.0)]);
    // R-R: il 25 % della mediana.
    let list = found(600, |w| {
        for second in 0..600 {
            let ms = match second {
                100 => 1249.0,
                300 => 750.0,
                _ => 1000.0,
            };
            rr(w, second, ms, true);
        }
    });
    assert_eq!(list, [proposal(Signal::Rr, at(300), None, 750.0, 1000.0)]);
}

#[test]
fn valori_vicini_una_sola_proposta() {
    let list = found(600, |w| {
        beats(
            w,
            600,
            &[(100, 80.0), (130, 90.0), (300, 80.0), (331, 80.0)],
        );
        // L'R-R negli stessi istanti resta una proposta a parte.
        for second in 0..600 {
            rr(w, second, if second == 100 { 500.0 } else { 1000.0 }, true);
        }
    });
    assert_eq!(
        list,
        [
            proposal(Signal::Hr, at(100), Some(at(130) + 1), 90.0, 60.0),
            proposal(Signal::Rr, at(100), None, 500.0, 1000.0),
            proposal(Signal::Hr, at(300), None, 80.0, 60.0),
            proposal(Signal::Hr, at(331), None, 80.0, 60.0),
        ]
    );
}

#[test]
fn mediana_non_attraversa_interruzioni() {
    // Un minuto a 90 dopo un cambio di collegamento, o dopo 10 secondi senza dati:
    // con una mediana sola sarebbe tutto fuori soglia.
    for (from, segment) in [(600, 2), (610, 1)] {
        let list = found(700, |w| {
            beats(w, 600, &[]);
            for second in from..from + 60 {
                hr(w, second, 90.0, segment);
            }
        });
        assert_eq!(list, [], "{from} {segment}");
    }
}

#[test]
fn tratto_non_valido_escluso() {
    let list = found(900, |w| {
        // Dentro il tratto: un picco e un minuto a 100.
        let other: Vec<_> = (300..360).map(|s| (s, 100.0)).collect();
        beats(w, 900, &other);
        w.event(at(300), "invalid_data_start", "reason=flat")
            .unwrap();
        w.event(at(360), "invalid_data_end", "").unwrap();
    });
    assert_eq!(list, []);
}

#[test]
fn rr_rifiutati_ignorati() {
    let night = |accepted| {
        found(600, |w| {
            for second in 0..600 {
                if second == 300 {
                    rr(w, second, 1900.0, accepted);
                } else {
                    rr(w, second, 1000.0, true);
                }
            }
        })
    };
    assert_eq!(night(false), []);
    assert_eq!(
        night(true),
        [proposal(Signal::Rr, at(300), None, 1900.0, 1000.0)]
    );
}

#[test]
fn rmssd_solo_finestre_utilizzabili() {
    let list = found(13 * 300, |w| {
        for index in 0..13 {
            match index {
                4 => hrv(w, index, 60.0, true),
                6 => hrv(w, index, 80.0, true),
                10 => hrv(w, index, 200.0, false),
                _ => hrv(w, index, 40.0, true),
            }
        }
    });
    assert_eq!(
        list,
        [
            proposal(Signal::Rmssd, at(1200), Some(at(1500)), 60.0, 40.0),
            proposal(Signal::Rmssd, at(1800), Some(at(2100)), 80.0, 40.0),
        ]
    );
}

#[test]
fn pochi_valori_nessuna_proposta() {
    let list = found(3600, |w| {
        beats(w, 9, &[(4, 100.0)]);
        hrv(w, 0, 40.0, true);
        hrv(w, 1, 100.0, true);
    });
    assert_eq!(list, []);
}

#[test]
fn mediana_zero_nessuna_proposta() {
    let list = found(5 * 300, |w| {
        for index in 0..5 {
            hrv(w, index, if index == 2 { 80.0 } else { 0.0 }, true);
        }
    });
    assert_eq!(list, []);
}
