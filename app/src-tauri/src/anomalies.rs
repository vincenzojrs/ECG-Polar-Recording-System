//! Anomalie proposte: gli scarti dalla mediana mobile della stessa notte. Le soglie
//! sono valori di partenza, non validati. Non è una diagnosi.

use crate::night::Night;
use crate::view;
use serde::{Deserialize, Serialize};

const SECOND: i64 = 1_000_000_000;
/// Metà dei 5 minuti della mediana di battito e R-R.
const HALF: i64 = 150 * SECOND;
/// Fuori soglia più vicini di così sono una sola proposta.
const NEAR: i64 = 30 * SECOND;
/// Finestre HRV per lato nella mediana.
const SIDE: usize = 6;
const MIN_VALUES: usize = 10;
const MIN_WINDOWS: usize = 3;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Signal {
    Hr,
    Rr,
    Rmssd,
}

impl Signal {
    /// Il tipo com'è scritto in `annotations.csv` e `anomalies.csv`.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Hr => "anomaly_hr",
            Self::Rr => "anomaly_rr",
            Self::Rmssd => "anomaly_rmssd",
        }
    }

    pub fn from_kind(kind: &str) -> Option<Self> {
        [Self::Hr, Self::Rr, Self::Rmssd]
            .into_iter()
            .find(|signal| signal.kind() == kind)
    }

    fn threshold(self, median: f64) -> f64 {
        match self {
            Self::Hr => 15.0,
            Self::Rr => 0.25 * median,
            Self::Rmssd => 0.5 * median,
        }
    }
}

/// Il valore più lontano di un tratto fuori soglia, con la sua mediana. `end_ns` è
/// esclusa e manca per un solo valore.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub signal: Signal,
    pub start_ns: i64,
    pub end_ns: Option<i64>,
    /// Dove sta `value`, solo per disegnarlo; per l'HRV a metà finestra.
    pub at_ns: i64,
    pub value: f64,
    pub median: f64,
}

/// Un valore di un segnale con la mediana attorno, se ha abbastanza valori.
pub(crate) struct Sample {
    start: i64,
    end: i64,
    /// Dove sta sul grafico: per una finestra, a metà.
    pub(crate) at: i64,
    value: f64,
    pub(crate) median: Option<f64>,
}

/// I valori di un segnale, divisi nei tratti che la mediana non attraversa.
pub(crate) fn series(night: &Night, signal: Signal) -> Vec<Vec<Sample>> {
    let invalid = view::spans(night, "invalid_data_start", "invalid_data_end");
    let points = match signal {
        Signal::Hr => &night.hr,
        Signal::Rr => &night.rr,
        Signal::Rmssd => {
            let windows = night.hrv.iter().filter(|row| row.usable_heuristic);
            let windows = windows.filter_map(|row| {
                let value = row.rmssd_candidate_ms?;
                Some((row.window_start_ns, row.window_end_ns, value))
            });
            let gaps = view::interruptions(night);
            return view::window_tracts(windows, &gaps, &invalid, false)
                .into_iter()
                .map(|tract| window_medians(&tract))
                .collect();
        }
    };
    let accepted = |ns| signal != Signal::Rr || !night.rr_rejected.contains(&ns);
    view::tracts(points, &invalid)
        .into_iter()
        .map(|mut tract| {
            tract.retain(|p| accepted(p.ns));
            let (mut low, mut high, mut near) = (0, 0, Vec::new());
            tract
                .iter()
                .map(|p| {
                    while high < tract.len() && tract[high].ns - p.ns <= HALF {
                        high += 1;
                    }
                    while p.ns - tract[low].ns > HALF {
                        low += 1;
                    }
                    near.clear();
                    near.extend(tract[low..high].iter().map(|p| p.value));
                    Sample {
                        start: p.ns,
                        end: p.ns,
                        at: p.ns,
                        value: p.value,
                        median: (near.len() >= MIN_VALUES).then(|| median(&mut near)),
                    }
                })
                .collect()
        })
        .collect()
}

fn window_medians(tract: &[(i64, i64, f64)]) -> Vec<Sample> {
    tract
        .iter()
        .enumerate()
        .map(|(i, &(start, end, value))| {
            let around = &tract[i.saturating_sub(SIDE)..(i + SIDE + 1).min(tract.len())];
            let mut near: Vec<f64> = around.iter().map(|w| w.2).collect();
            Sample {
                start,
                end,
                at: view::middle(start, end),
                value,
                median: (near.len() >= MIN_WINDOWS).then(|| median(&mut near)),
            }
        })
        .collect()
}

/// Con un numero pari di valori, la media dei due centrali. `values` non è vuoto.
fn median(values: &mut [f64]) -> f64 {
    let middle = values.len() / 2;
    let even = values.len() % 2 == 0;
    let (below, &mut upper, _) = values.select_nth_unstable_by(middle, f64::total_cmp);
    if !even {
        return upper;
    }
    let lower = below.iter().copied().fold(f64::MIN, f64::max);
    (lower + upper) / 2.0
}

/// Le proposte di tutta la notte, in ordine di orario.
pub fn find(night: &Night) -> Vec<Proposal> {
    let mut found: Vec<Proposal> = Vec::new();
    for signal in [Signal::Hr, Signal::Rr, Signal::Rmssd] {
        for tract in series(night, signal) {
            // La prima proposta di questo tratto e l'ultimo valore fuori soglia.
            let (first, mut last) = (found.len(), 0);
            for sample in tract {
                let Some(median) = sample.median else {
                    continue;
                };
                let far = (sample.value - median).abs();
                if median <= 0.0 || far < signal.threshold(median) {
                    continue;
                }
                let joins = signal != Signal::Rmssd && sample.start - last <= NEAR;
                last = sample.start;
                if joins && found.len() > first {
                    if let Some(open) = found.last_mut() {
                        open.end_ns = Some(sample.start + 1);
                        if far > (open.value - open.median).abs() {
                            (open.at_ns, open.value) = (sample.at, sample.value);
                            open.median = median;
                        }
                        continue;
                    }
                }
                found.push(Proposal {
                    signal,
                    start_ns: sample.start,
                    end_ns: (signal == Signal::Rmssd).then_some(sample.end),
                    at_ns: sample.at,
                    value: sample.value,
                    median,
                });
            }
        }
    }
    found.sort_by_key(|p| p.start_ns);
    found
}
