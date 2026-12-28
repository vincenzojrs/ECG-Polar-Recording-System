//! Una notte registrata, letta per intero in memoria. Nessun file viene scritto.

use crate::csv;
use crate::session::{Stream, STREAMS};
use crate::sessions::{read_events, stream, State, Summary};
use crate::source::Source;
use std::collections::BTreeSet;
use std::io::{self, BufRead, Read as _};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Passo della panoramica ECG.
const BUCKET_NS: i64 = 100_000_000;
/// Pochi, per non togliere tutto il processore a una registrazione in corso.
const THREADS: usize = 4;
const ANNOTATIONS: &str = "annotations.csv";
const MAX_ECG_LINE: u64 = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub ns: i64,
    pub value: f64,
    pub segment: u32,
}

/// Minimo e massimo in mV dei campioni di 100 ms.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    pub ns: i64,
    pub min: f32,
    pub max: f32,
    pub segment: u32,
}

/// Una riga di `NNN_hrv.csv`; `window_start_utc` ripete l'inizio e non serve.
#[derive(Clone, Debug, PartialEq)]
pub struct HrvRow {
    pub window_start_ns: i64,
    pub window_end_ns: i64,
    pub window_duration_s: Option<f64>,
    pub complete_window: bool,
    pub rr_count: usize,
    pub accepted_count: usize,
    pub coverage_fraction: Option<f64>,
    pub accepted_fraction: Option<f64>,
    pub usable_heuristic: bool,
    pub mean_rr_ms: Option<f64>,
    pub hr_from_mean_rr_bpm: Option<f64>,
    pub sdrr_ms: Option<f64>,
    pub rmssd_rr_ms: Option<f64>,
    pub pnn50_rr_pct: Option<f64>,
    pub successive_pairs: usize,
    pub sdnn_candidate_ms: Option<f64>,
    pub rmssd_candidate_ms: Option<f64>,
    pub pnn50_candidate_pct: Option<f64>,
    pub candidate_pairs: usize,
    pub nn_verified: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventRow {
    pub ns: i64,
    pub name: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub start_ns: i64,
    pub end_ns: Option<i64>,
    pub kind: String,
    pub text: String,
    pub quality: String,
}

/// L'ora di un file illeggibile in cui a un grafico mancano dati.
#[derive(Debug, PartialEq)]
pub struct Lost {
    pub file: String,
    /// "battito", "rr", "hrv" o "ecg".
    pub chart: &'static str,
    pub hour: u64,
    /// Fino a qui le righe sono tenute; `None` se dell'ora non resta nulla.
    pub kept_ns: Option<i64>,
}

#[derive(Debug)]
pub struct Night {
    pub summary: Summary,
    pub hr: Vec<Point>,
    pub rr: Vec<Point>,
    pub ecg: Vec<Bucket>,
    pub hrv: Vec<HrvRow>,
    pub events: Vec<EventRow>,
    pub annotations: Vec<Note>,
    pub unreadable: Vec<String>,
    /// L'ora più recente scritta in un file qualsiasi.
    pub last_ns: Option<i64>,
    pub lost: Vec<Lost>,
}

/// Il contenuto di un file.
#[derive(Default)]
struct Part {
    hr: Vec<Point>,
    rr: Vec<Point>,
    ecg: Vec<Bucket>,
    hrv: Vec<HrvRow>,
    events: Vec<EventRow>,
    annotations: Vec<Note>,
    last_ns: Option<i64>,
}

impl Part {
    fn seen(&mut self, ns: i64) {
        self.last_ns = self.last_ns.max(Some(ns));
    }

    /// Il grafico dei dati di tipo `kind` e fin dove arrivano le righe lette.
    fn chart(&self, kind: usize) -> (Option<&'static str>, Option<i64>) {
        let last = |points: &[Point]| points.iter().map(|p| p.ns).max();
        match kind {
            k if k == Stream::Hr as usize => (Some("battito"), last(&self.hr)),
            k if k == Stream::Rr as usize => (Some("rr"), last(&self.rr)),
            k if k == Stream::Hrv as usize => {
                let end = self.hrv.iter().map(|r| r.window_end_ns).max();
                (Some("hrv"), end)
            }
            k if k == Stream::Ecg as usize => {
                let end = self
                    .ecg
                    .iter()
                    .map(|b| b.ns.saturating_add(BUCKET_NS))
                    .max();
                (Some("ecg"), end)
            }
            _ => (None, None),
        }
    }
}

/// Mette in `Part` i campi di una riga.
type Row = fn(&[&str], &mut Part) -> io::Result<()>;

struct Job {
    name: String,
    /// Ora e tipo di `NNN_tipo.csv`; `None` per le annotazioni.
    stream: Option<(u64, usize)>,
}

impl Night {
    pub fn load(summary: Summary) -> io::Result<Night> {
        if summary.state == State::Unreadable {
            return Err(invalid());
        }
        let mut jobs: Vec<Job> = summary
            .source
            .names()?
            .into_iter()
            .filter_map(|name| {
                let stream = stream(&name);
                (stream.is_some() || name == ANNOTATIONS).then_some(Job { name, stream })
            })
            .collect();
        let found: BTreeSet<(u64, usize)> = jobs.iter().filter_map(|j| j.stream).collect();
        let last_hour = found.iter().map(|&(hour, _)| hour).max().unwrap_or(0);
        // La prima ora c'è sempre: la crea l'avvio.
        let hours: BTreeSet<u64> = found.iter().map(|&(hour, _)| hour).chain([0]).collect();
        for &hour in &hours {
            for (kind, (suffix, _)) in STREAMS.iter().enumerate() {
                if !found.contains(&(hour, kind)) {
                    let name = format!("{hour:03}_{suffix}.csv");
                    let stream = Some((hour, kind));
                    jobs.push(Job { name, stream });
                }
            }
        }

        // Ogni thread prende il prossimo file libero.
        let next = AtomicUsize::new(0);
        let source = &summary.source;
        let interrupted = summary.state == State::Interrupted;
        let mut results: Vec<(usize, Part, io::Result<()>)> = std::thread::scope(|scope| {
            let work = || {
                let mut done = Vec::new();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else {
                        return done;
                    };
                    let mut part = Part::default();
                    let read = read_file(source, job, &mut part);
                    done.push((index, part, read));
                }
            };
            let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(work)).collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
                .collect()
        });
        results.sort_by_key(|r| r.0);

        let mut all = Part::default();
        let mut unreadable = Vec::new();
        let mut lost_rr = BTreeSet::new();
        let mut lost = Vec::new();
        let mut hrv = Vec::new();
        for (index, part, read) in results {
            let Job { name, stream } = &jobs[index];
            if let Err(error) = read {
                // Interrotta: nell'ultima ora restano le righe prima di quella rovinata,
                // e un file può non esserci.
                let kept = interrupted && stream.is_some_and(|(hour, _)| hour == last_hour);
                let missing = error.kind() == io::ErrorKind::NotFound;
                // Il primo file degli eventi non manca mai: come nell'elenco.
                let first_events = *stream == Some((0, Stream::Events as usize));
                let report = !kept || !missing || first_events;
                if report {
                    unreadable.push(name.clone());
                }
                // Senza R-R dell'ora, nemmeno l'HRV.
                if !kept || (!missing && part.rr.is_empty()) {
                    if let Some((hour, kind)) = *stream {
                        if kind == Stream::Rr as usize {
                            lost_rr.insert(hour);
                        }
                    }
                }
                if let Some((hour, kind)) = stream.filter(|_| report) {
                    let (chart, last) = part.chart(kind);
                    let mut add = |chart, kept_ns| {
                        let file = name.clone();
                        lost.push(Lost {
                            file,
                            chart,
                            hour,
                            kept_ns,
                        });
                    };
                    if let Some(chart) = chart {
                        add(chart, last.filter(|_| kept));
                    }
                    if kind == Stream::Rr as usize && lost_rr.contains(&hour) {
                        add("hrv", None);
                    }
                }
                if !kept {
                    continue;
                }
            }
            all.hr.extend(part.hr);
            all.rr.extend(part.rr);
            all.ecg.extend(part.ecg);
            all.events.extend(part.events);
            all.annotations.extend(part.annotations);
            all.last_ns = all.last_ns.max(part.last_ns);
            if let Some((hour, _)) = *stream {
                hrv.push((hour, part.hrv));
            }
        }
        // Senza R-R l'HRV dell'ora si scarta per intero, anche quella già letta.
        for gap in &mut lost {
            if gap.chart == "hrv" && lost_rr.contains(&gap.hour) {
                gap.kept_ns = None;
            }
        }
        for (hour, rows) in hrv {
            if !lost_rr.contains(&hour) {
                all.hrv.extend(rows);
            }
        }

        // I file orari possono sovrapporsi.
        all.hr.sort_by_key(|p| p.ns);
        all.rr.sort_by_key(|p| p.ns);
        all.ecg.sort_by_key(|b| (b.ns, b.segment));
        all.ecg.dedup_by(|next, kept| {
            let same = (next.ns, next.segment) == (kept.ns, kept.segment);
            if same {
                kept.min = kept.min.min(next.min);
                kept.max = kept.max.max(next.max);
            }
            same
        });
        all.hrv.sort_by_key(|r| r.window_start_ns);
        all.events.sort_by_key(|e| e.ns);
        all.annotations.sort_by_key(|n| n.start_ns);
        Ok(Night {
            summary,
            hr: all.hr,
            rr: all.rr,
            ecg: all.ecg,
            hrv: all.hrv,
            events: all.events,
            annotations: all.annotations,
            unreadable,
            last_ns: all.last_ns,
            lost,
        })
    }
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

fn parse<T: FromStr>(field: &str) -> io::Result<T> {
    field.parse().map_err(|_| invalid())
}

/// NaN e infinito non sono valori: la riga non è valida.
fn finite(field: &str) -> io::Result<f64> {
    let value: f64 = parse(field)?;
    value.is_finite().then_some(value).ok_or_else(invalid)
}

fn optional<T: FromStr>(field: &str) -> io::Result<Option<T>> {
    (!field.is_empty()).then(|| parse(field)).transpose()
}

fn read_file(source: &Source, job: &Job, part: &mut Part) -> io::Result<()> {
    let name = &job.name;
    let Some((_, kind)) = job.stream else {
        return read_annotations(source, name, part);
    };
    if kind == Stream::Ecg as usize {
        return source.read(name, &mut |input| read_ecg(input, part));
    }
    if kind == Stream::Events as usize {
        return read_events(source, name, &mut |ns, event, detail| {
            part.seen(ns);
            part.events.push(EventRow {
                ns,
                name: event.into(),
                detail: detail.into(),
            });
        });
    }
    let (columns, row): (&[&str], Row) = match kind {
        k if k == Stream::Hr as usize => (
            &["timestamp_unix_ns", "hr_bpm", "connection_segment"],
            |f, part| {
                let point = point(f)?;
                part.seen(point.ns);
                // Zero vuol dire che la fascia non ha un battito.
                if point.value > 0.0 {
                    part.hr.push(point);
                }
                Ok(())
            },
        ),
        k if k == Stream::Rr as usize => (
            &["timestamp_unix_ns", "rr_ms", "connection_segment"],
            |f, part| {
                let point = point(f)?;
                part.seen(point.ns);
                part.rr.push(point);
                Ok(())
            },
        ),
        k if k == Stream::Hrv as usize => (&HRV_COLUMNS, |f, part| {
            let row = hrv_row(f)?;
            part.seen(row.window_end_ns);
            part.hrv.push(row);
            Ok(())
        }),
        // Dell'orologio serve solo l'ora.
        _ => (&["timestamp_unix_ns"], |f, part| {
            part.seen(parse(f[0])?);
            Ok(())
        }),
    };
    source.read(name, &mut |input| {
        // Questi file non hanno virgolette: se restano aperte, è rovinato.
        match csv::table(input, name, columns, &mut |fields| row(fields, part))? {
            true => Err(invalid()),
            false => Ok(()),
        }
    })
}

fn point(fields: &[&str]) -> io::Result<Point> {
    Ok(Point {
        ns: parse(fields[0])?,
        value: finite(fields[1])?,
        segment: parse(fields[2])?,
    })
}

const HRV_COLUMNS: [&str; 20] = [
    "window_start_unix_ns",
    "window_end_unix_ns",
    "window_duration_s",
    "complete_window",
    "rr_count",
    "accepted_count",
    "coverage_fraction",
    "accepted_fraction",
    "usable_heuristic",
    "mean_rr_ms",
    "hr_from_mean_rr_bpm",
    "sdrr_ms",
    "rmssd_rr_ms",
    "pnn50_rr_pct",
    "successive_pairs",
    "sdnn_candidate_ms",
    "rmssd_candidate_ms",
    "pnn50_candidate_pct",
    "candidate_pairs",
    "nn_verified",
];

/// Vuoto se il valore non c'è.
fn measure(field: &str) -> io::Result<Option<f64>> {
    (!field.is_empty()).then(|| finite(field)).transpose()
}

/// I campi nell'ordine di `HRV_COLUMNS`.
fn hrv_row(f: &[&str]) -> io::Result<HrvRow> {
    Ok(HrvRow {
        window_start_ns: parse(f[0])?,
        window_end_ns: parse(f[1])?,
        window_duration_s: measure(f[2])?,
        complete_window: parse(f[3])?,
        rr_count: parse(f[4])?,
        accepted_count: parse(f[5])?,
        coverage_fraction: measure(f[6])?,
        accepted_fraction: measure(f[7])?,
        usable_heuristic: parse(f[8])?,
        mean_rr_ms: measure(f[9])?,
        hr_from_mean_rr_bpm: measure(f[10])?,
        sdrr_ms: measure(f[11])?,
        rmssd_rr_ms: measure(f[12])?,
        pnn50_rr_pct: measure(f[13])?,
        successive_pairs: parse(f[14])?,
        sdnn_candidate_ms: measure(f[15])?,
        rmssd_candidate_ms: measure(f[16])?,
        pnn50_candidate_pct: measure(f[17])?,
        candidate_pairs: parse(f[18])?,
        nn_verified: parse(f[19])?,
    })
}

fn read_annotations(source: &Source, name: &str, part: &mut Part) -> io::Result<()> {
    let columns = ["start_unix_ns", "end_unix_ns", "type", "value", "quality"];
    source.read(name, &mut |input| {
        csv::table(input, name, &columns, &mut |f| {
            let note = Note {
                start_ns: parse(f[0])?,
                end_ns: optional(f[1])?,
                kind: f[2].into(),
                text: f[3].into(),
                quality: f[4].into(),
            };
            part.seen(note.end_ns.unwrap_or(note.start_ns));
            part.annotations.push(note);
            Ok(())
        })
        .map(drop)
    })
}

/// Milioni di righe: si leggono una alla volta, senza il lettore generale e senza
/// allocazioni. Il file non ha testi tra virgolette.
fn read_ecg(input: &mut dyn BufRead, part: &mut Part) -> io::Result<()> {
    let mut line = Vec::new();
    // Posizione di ora, mV e collegamento, e numero di colonne.
    let mut columns = None;
    loop {
        line.clear();
        (&mut *input)
            .take(MAX_ECG_LINE)
            .read_until(b'\n', &mut line)?;
        // Una riga finale senza a capo è troncata; oltre il limite il file è rovinato.
        let Some(text) = line.strip_suffix(b"\n") else {
            if line.len() as u64 == MAX_ECG_LINE {
                return Err(invalid());
            }
            return columns.map(drop).ok_or_else(invalid);
        };
        let text = std::str::from_utf8(text).map_err(|_| invalid())?;
        let fields = text.strip_suffix('\r').unwrap_or(text).split(',');
        let Some((wanted, length)) = columns else {
            let find = |name| fields.clone().position(|f| f == name).ok_or_else(invalid);
            let wanted = [
                find("timestamp_unix_ns")?,
                find("ecg_mv")?,
                find("connection_segment")?,
            ];
            columns = Some((wanted, fields.count()));
            continue;
        };
        let mut values = [""; 3];
        let mut count = 0;
        for field in fields {
            if let Some(i) = wanted.iter().position(|&w| w == count) {
                values[i] = field;
            }
            count += 1;
        }
        let mv: f32 = parse(values[1])?;
        if count != length || !mv.is_finite() {
            return Err(invalid());
        }
        let ns: i64 = parse(values[0])?;
        let segment = parse(values[2])?;
        part.seen(ns);
        let start = ns.div_euclid(BUCKET_NS).saturating_mul(BUCKET_NS);
        match part.ecg.last_mut() {
            Some(b) if b.ns == start && b.segment == segment => {
                b.min = b.min.min(mv);
                b.max = b.max.max(mv);
            }
            _ => part.ecg.push(Bucket {
                ns: start,
                min: mv,
                max: mv,
                segment,
            }),
        }
    }
}
