//! Ciò che la pagina disegna di una notte: intervalli, curve ridotte, tabelle e testi.

use crate::anomalies::{find, series, Signal};
use crate::night::{Bucket, EventRow, Night, Note, Point};
use crate::sessions::{State, Summary};
use crate::source::Source;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const SECOND: i64 = 1_000_000_000;
/// Sotto, l'HRV si disegna come una linea per finestra.
const HRV_WINDOW_NS: i64 = 300 * SECOND;
/// Fino a qui l'ECG mostra i campioni originali.
pub const ORIGINAL_ECG_NS: i64 = 30 * SECOND;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Rmssd,
    Sdrr,
    MeanRr,
    Pnn50,
}

/// Punti `[ms, minimo, massimo]`, un elenco per ogni tratto senza buchi.
#[derive(Default, Serialize)]
pub struct Curva {
    pub tratti: Vec<Vec<[f64; 3]>>,
    pub basso: f64,
    pub alto: f64,
}

impl Finestra {
    fn value(&self, metric: Metric) -> Option<f64> {
        match metric {
            Metric::Rmssd => self.rmssd,
            Metric::Sdrr => self.sdrr,
            Metric::MeanRr => self.rr_medio,
            Metric::Pnn50 => self.pnn50,
        }
    }
}

#[derive(Serialize)]
pub struct Chart {
    pub da_ms: i64,
    pub a_ms: i64,
    pub tacche: Vec<Tacca>,
    pub battito: Curva,
    pub rr: Curva,
    pub hrv: Curva,
    pub ecg: Curva,
    /// `ecg` sono i campioni registrati e non la panoramica ridotta.
    pub ecg_originale: bool,
    pub segni: Vec<Segno>,
    pub finestre: Vec<Finestra>,
    pub nota_hrv: &'static str,
    /// Da mostrare accanto all'R-R medio, anche con i filtrati.
    pub nota_rr_medio: &'static str,
    /// Le medie mobili chieste, per l'intervallo disegnato.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
}

/// Le ampiezze delle medie mobili accese: secondi per battito e R-R, finestre per l'HRV.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct Averages {
    pub hr: Option<u32>,
    pub rr: Option<u32>,
    pub hrv: Option<usize>,
}

#[derive(Default, Serialize)]
pub struct Media {
    pub battito: Curva,
    pub rr: Curva,
    pub hrv: Curva,
}

/// Una riga della tabella delle finestre HRV.
#[derive(Serialize)]
pub struct Finestra {
    pub da_ms: i64,
    pub a_ms: i64,
    pub ora: String,
    pub rr_medio: Option<f64>,
    pub sdrr: Option<f64>,
    pub rmssd: Option<f64>,
    pub pnn50: Option<f64>,
    pub copertura: Option<String>,
    pub segnalati: usize,
    pub valori: String,
}

#[derive(Serialize)]
pub struct Tacca {
    pub ms: i64,
    pub testo: String,
}

/// Al massimo nove, alle ore tonde del fuso, anche se l'intervallo dura anni.
fn ticks(zone: &TimeZone, from: i64, to: i64) -> Vec<Tacca> {
    const STEPS: [i64; 16] = [
        2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10_800, 21_600, 43_200,
    ];
    let span = (to / SECOND).saturating_sub(from / SECOND).max(1);
    // Oltre, si divide in otto parti.
    let step = STEPS.into_iter().find(|step| span / step <= 8);
    let step = step.unwrap_or(span / 8 + 1);
    let offset = i64::from(zone.to_offset(zoned(zone, from).timestamp()).seconds());
    // Il primo secondo intero da `from` che nel fuso è un multiplo del passo.
    let mut at = from.div_euclid(SECOND) + i64::from(from.rem_euclid(SECOND) > 0);
    at += (step - (at + offset).rem_euclid(step)) % step;
    let mut ticks = Vec::new();
    while at <= to / SECOND {
        ticks.push(Tacca {
            ms: at * 1000,
            testo: hms(zone, at * SECOND),
        });
        at += step;
    }
    ticks
}

#[derive(Serialize)]
pub struct Segno {
    /// "interruzione", "non_valido", "annotazione" o "non_disponibile".
    pub tipo: &'static str,
    /// Il grafico del segno: "battito", "rr", "hrv" o "ecg"; `None` vale per tutti.
    pub grafico: Option<&'static str>,
    pub da_ms: i64,
    pub a_ms: Option<i64>,
    pub testo: String,
}

/// Inizio e fine della notte; la fine di una sessione interrotta è l'ultimo dato.
pub fn bounds(night: &Night) -> (i64, i64) {
    let start = night.summary.start_ns.unwrap_or(0);
    let start = start - start.rem_euclid(SECOND);
    let end = night.summary.end_ns.or(night.last_ns);
    (start, end.map_or(start, |end| end.max(start)))
}

/// La prima volta, da `from` in poi, che l'orologio della sessione segna `time`.
/// Bastano tre giorni: nessun giro in proporzione alla durata.
fn first_at(zone: &TimeZone, from: i64, time: Time) -> Option<i64> {
    let mut date = zoned(zone, from).date();
    for _ in 0..3 {
        let instants = zone.to_ambiguous_timestamp(date.to_datetime(time));
        let found = [instants.earlier(), instants.later()]
            .into_iter()
            .filter_map(|t| i64::try_from(t.ok()?.as_nanosecond()).ok())
            .find(|&ns| ns >= from && zoned(zone, ns).time() == time);
        if found.is_some() {
            return found;
        }
        date = date.tomorrow().ok()?;
    }
    None
}

pub(crate) fn zoned(zone: &TimeZone, ns: i64) -> ZonedDateTime {
    // Ogni `i64` di nanosecondi sta nei limiti di `Timestamp`.
    Timestamp::from_nanosecond(ns.into())
        .unwrap_or_default()
        .to_zoned_datetime(zone.clone())
}

/// Da due istanti in millisecondi, in qualunque ordine, all'intervallo in nanosecondi:
/// almeno 10 secondi attorno al centro, e sempre dentro la notte.
pub fn window(night: &Night, da_ms: i64, a_ms: i64) -> (i64, i64) {
    let (start, end) = bounds(night);
    let ns = |ms: i64| ms.saturating_mul(1_000_000);
    let (from, to) = (ns(da_ms.min(a_ms)), ns(da_ms.max(a_ms)));
    let asked = to.saturating_sub(from);
    let length = asked.max(10 * SECOND);
    let from = from.saturating_sub((length - asked) / 2);
    let length = length.min(end - start);
    let from = from.clamp(start, end - length);
    (from, from + length)
}

fn clock(text: &str) -> Result<Time, String> {
    let shape = text.len() == 8
        && text.bytes().enumerate().all(|(i, b)| match i {
            2 | 5 => b == b':',
            _ => b.is_ascii_digit(),
        });
    let time = if shape { text.parse().ok() } else { None };
    time.ok_or_else(|| "Scrivi le ore nel formato hh:mm:ss.".into())
}

/// I valori all'istante del cursore. Ciò che non c'è manca.
#[derive(Serialize)]
pub struct Values {
    pub ora: String,
    pub battito: Option<f64>,
    pub rr: Option<f64>,
    pub hrv: Option<f64>,
    pub ecg_mv: Option<f64>,
}

/// Battito e R-R: il punto più vicino entro 4 s. HRV: la finestra che contiene
/// l'istante. ECG: il campione più vicino entro 1/130 s, riletto dai file solo con
/// `ecg`, che la pagina chiede nelle viste di 30 s o meno.
pub fn values(night: &Night, ms: i64, hrv: Metric, screened: bool, ecg: bool) -> Values {
    let ns = ms.saturating_mul(1_000_000);
    let near = |points: &[Point], within: i64| {
        let grid = Grid::new(ns.saturating_sub(within), ns.saturating_add(within), 1);
        let found = grid.inside(points, |p| p.ns).iter();
        found.min_by_key(|p| p.ns.abs_diff(ns)).map(|p| p.value)
    };
    let instant = Grid::new(ns, ns.saturating_add(1), 1);
    let window = windows(night, &instant, screened, &[]).pop();
    let step = SECOND / 130;
    let sample = || night.ecg_samples(ns.saturating_sub(step), ns.saturating_add(step));
    Values {
        ora: hms(&night.summary.zone, ns),
        battito: near(&night.hr, 4 * SECOND),
        rr: near(&night.rr, 4 * SECOND),
        hrv: window.and_then(|w| w.value(hrv)),
        ecg_mv: ecg
            .then(sample)
            .and_then(Result::ok)
            .and_then(|samples| near(&samples, step)),
    }
}

#[derive(Serialize)]
pub struct Listing {
    pub cartella: String,
    pub sessioni: Vec<Riga>,
}

/// Una riga dell'elenco. Ciò che non si sa manca.
#[derive(Serialize)]
pub struct Riga {
    pub id: u64,
    pub nome: String,
    pub data: Option<String>,
    pub inizio: Option<String>,
    pub durata: Option<String>,
    pub stato: &'static str,
    pub note: Vec<String>,
    pub apribile: bool,
}

pub fn row(id: u64, summary: &Summary) -> Riga {
    let zone = &summary.zone;
    let ended = matches!(summary.state, State::Completed | State::WriteError);
    let mut note = Vec::new();
    if summary.state == State::Recording {
        note.push("Si apre dopo lo stop".into());
    } else {
        if summary.auto_stop_ns.is_some() {
            note.push("Stop automatico".into());
        }
        // Con eventi illeggibili il conteggio è parziale.
        let events_lost = has_events_file(&summary.unreadable);
        let count = summary.interruptions.count;
        if count > 0 && !events_lost {
            note.push(interruptions_text(count));
        }
        if !summary.unreadable.is_empty() && summary.state != State::Unreadable {
            note.push("File illeggibile".into());
        }
        // Ciò che non viene da una cartella viene da uno ZIP.
        if !matches!(summary.source, Source::Folder(_)) {
            note.push("Da ZIP".into());
        }
    }
    Riga {
        id,
        nome: summary.name.clone(),
        data: summary
            .start_ns
            .map(|ns| zoned(zone, ns).strftime("%d/%m/%Y").to_string()),
        inizio: summary.start_ns.map(|ns| hms(zone, ns)),
        durata: summary
            .start_ns
            .zip(summary.end_ns)
            .filter(|_| ended)
            .map(|(start, end)| duration(end.saturating_sub(start).max(0))),
        stato: match summary.state {
            State::Completed => "Completata",
            State::Interrupted => "Interrotta",
            State::WriteError => "Chiusa per errore di scrittura",
            State::Recording => "In registrazione",
            State::Unreadable => "Illeggibile",
        },
        note,
        apribile: !matches!(summary.state, State::Recording | State::Unreadable),
    }
}

fn interruptions_text(count: usize) -> String {
    if count == 1 {
        "1 interruzione".into()
    } else {
        format!("{count} interruzioni")
    }
}

#[derive(Serialize)]
pub struct Detail {
    /// La cartella o l'archivio: la pagina la rimanda con ogni modifica.
    pub chiave: String,
    /// Perché non si può annotare; `None` se si può.
    pub non_annotabile: Option<&'static str>,
    /// A parte: da ZIP il motivo qui sopra è un altro.
    pub annotazioni_illeggibili: bool,
    /// Nome della cartella o dell'archivio.
    pub nome: String,
    pub giorno: String,
    pub data: String,
    pub inizio: String,
    pub fine: String,
    pub fuso: String,
    pub stato: String,
    pub titolo: String,
    pub testo: String,
    /// "info" o "warn".
    pub livello: &'static str,
    /// Gli altri stati che valgono insieme a quello del titolo.
    pub altri: Vec<Avviso>,
    pub ultimo_dato: Option<String>,
    pub durata: Option<String>,
    pub battito_medio: Option<u32>,
    pub interruzioni: Option<usize>,
    pub in_totale: Option<String>,
    pub fascia: String,
    pub eventi: Vec<Evento>,
    pub annotazioni: Vec<Annotazione>,
}

#[derive(Debug, Serialize)]
pub struct Annotazione {
    pub id: u64,
    pub inizio: String,
    pub fine: Option<String>,
    pub tipo: String,
    /// Il tipo com'è scritto nel file.
    pub codice: String,
    pub nota: Option<String>,
    pub origine: String,
    /// Solo le righe scritte a mano.
    pub modificabile: bool,
}

#[derive(Serialize)]
pub struct Evento {
    pub ora: String,
    pub evento: String,
    pub dettaglio: String,
}

/// La tabella degli eventi. I dettagli interni, in inglese, non si mostrano.
pub(crate) fn events(night: &Night) -> Vec<Evento> {
    // Nome e ora di apertura dell'ultimo tratto, per dire quanto è durato.
    let mut lost = None;
    let mut invalid = None;
    // Come in `spans`: con eventi persi una nuova apertura sostituisce la precedente.
    let events_lost = events_lost(night);
    night
        .events
        .iter()
        .map(|e| {
            let mut detail = String::new();
            let name = match e.name.as_str() {
                "recording_started" => {
                    detail = "Registrazione avviata".into();
                    "Avvio"
                }
                "recording_stopped" => {
                    if night.summary.state == State::Completed {
                        let how = match night.summary.auto_stop_ns {
                            Some(_) => "Stop automatico",
                            None => "Fermata a mano",
                        };
                        detail = format!("{how}, sessione completata");
                    }
                    "Fine"
                }
                "auto_stop" => {
                    detail = "15 minuti continui di dati non validi".into();
                    "Stop automatico"
                }
                "disconnected" => {
                    if events_lost {
                        lost = None;
                    }
                    lost.get_or_insert(e.ns);
                    detail = "Riconnessione automatica avviata".into();
                    "Collegamento perso"
                }
                "connected" => {
                    if let Some(from) = lost.take() {
                        detail = format!("Interruzione di {}", duration(e.ns.saturating_sub(from)));
                    }
                    "Ricollegata"
                }
                "invalid_data_start" => {
                    let reason = reason(e);
                    detail = invalid_reason(e).into();
                    if events_lost {
                        invalid = None;
                    }
                    invalid.get_or_insert((e.ns, reason == "noise"));
                    "Segnale non valido"
                }
                "invalid_data_end" if e.detail == "session_closed" => {
                    "Tratto non valido fino alla chiusura"
                }
                "invalid_data_end" => {
                    if let Some((from, noise)) = invalid.take() {
                        let what = if noise { "Rumore finito" } else { "Finito" };
                        detail = format!("{what} dopo {}", duration(e.ns.saturating_sub(from)));
                    }
                    "Segnale valido"
                }
                "write_error" => "Errore di scrittura",
                _ => "Avviso tecnico",
            };
            Evento {
                ora: hms(&night.summary.zone, e.ns),
                evento: name.into(),
                dettaglio: detail,
            }
        })
        .collect()
}

/// Il motivo a video di un `invalid_data_start`.
pub(crate) fn invalid_reason(event: &EventRow) -> &'static str {
    match reason(event) {
        "noise" => "Rumore",
        "no_contact" => "Contatto assente",
        "missing_data" => "Nessun ECG",
        "flat" => "Segnale piatto",
        _ => "",
    }
}

/// Il motivo di un `invalid_data_start`.
fn reason(event: &EventRow) -> &str {
    let reason = event.detail.strip_prefix("reason=");
    reason.and_then(|r| r.split(';').next()).unwrap_or_default()
}

#[derive(Serialize)]
pub struct Avviso {
    pub titolo: String,
    pub testo: String,
}

fn has_events_file(files: &[String]) -> bool {
    files.iter().any(|f| f.ends_with("_events.csv"))
}

pub(crate) fn events_lost(night: &Night) -> bool {
    has_events_file(&night.unreadable) || has_events_file(&night.summary.unreadable)
}

/// Gli stati che valgono, nell'ordine dei titoli.
fn states(night: &Night, unreadable: &BTreeSet<&str>) -> Vec<Avviso> {
    let summary = &night.summary;
    let mut states = Vec::new();
    let mut add = |titolo: &str, testo: String| {
        let titolo = titolo.into();
        states.push(Avviso { titolo, testo });
    };
    if summary.state == State::WriteError {
        add("Chiusa per errore di scrittura", "La registrazione si è fermata per un errore di scrittura. Si consultano i dati scritti.".into());
    }
    if summary.state == State::Interrupted {
        add("Sessione interrotta", "La registrazione non è stata chiusa. Si consultano i dati scritti fino all'interruzione; il resto non esiste. Lo Shift non è disponibile.".into());
    }
    if !unreadable.is_empty() {
        add("File illeggibile", unreadable_text(night, unreadable));
    }
    if let Some(ns) = summary.auto_stop_ns {
        let at = hms(&summary.zone, ns);
        add("Perché è finita", format!("Stop automatico alle {at} dopo 15 minuti continui di dati non validi. Il rumore registrato resta nei file."));
    }
    let count = summary.interruptions.count;
    if count > 0 && events_lost(night) {
        add("Buchi nei dati", "Interruzioni non disponibili: eventi illeggibili. Le curve restano spezzate: i buchi non si colmano.".into());
    } else if count > 0 {
        let number = interruptions_text(count);
        let total = summary.interruptions.total_ns.map_or_else(
            || "durata totale non disponibile".to_string(),
            |ns| format!("{} in totale", duration(ns)),
        );
        add(
            "Buchi nei dati",
            format!("{number}, {total}. Le curve restano spezzate: i buchi non si colmano."),
        );
    }
    // Ciò che non viene da una cartella viene da uno ZIP.
    if !matches!(summary.source, Source::Folder(_)) {
        add("Aperta da archivio ZIP", "Si può consultare. Per annotare o creare una copia con scarto, prima estrai l'archivio in una cartella.".into());
    }
    states
}

fn unreadable_text(night: &Night, unreadable: &BTreeSet<&str>) -> String {
    let names: Vec<&str> = unreadable.iter().copied().collect();
    let subject = match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => {
            format!("I file {} e {last} non si possono leggere", rest.join(", "))
        }
        _ => format!("Il file {} non si può leggere", names.join("")),
    };
    // Gli R-R di un'ora persi per intero portano con sé l'HRV.
    let rr_lost = night
        .lost
        .iter()
        .any(|l| l.chart == "hrv" && l.file.ends_with("_rr.csv"));
    let rr = if rr_lost {
        "; R-R e HRV di quell'ora sono non disponibili"
    } else {
        ""
    };
    format!("{subject}. Gli altri dati restano disponibili{rr}. Nessun file è stato modificato.")
}

/// Che cosa identifica la sessione aperta.
pub(crate) fn key(summary: &Summary) -> String {
    match &summary.source {
        Source::Folder(path) => path.display().to_string(),
        Source::Zip { archive, .. } => archive.display().to_string(),
    }
}

/// `annotations.csv` c'è ma non si legge per intero.
pub(crate) fn notes_illegible(night: &Night) -> bool {
    let unreadable = night.unreadable.iter().any(|f| f == "annotations.csv");
    unreadable || night.annotations_partial
}

/// Perché le annotazioni di questa sessione non si possono scrivere.
pub(crate) fn not_annotatable(night: &Night) -> Option<&'static str> {
    if !matches!(night.summary.source, Source::Folder(_)) {
        Some("Per annotare estrai prima l'archivio.")
    } else if night.summary.state == State::Interrupted {
        Some("Annotazioni non disponibili per una sessione interrotta.")
    } else if notes_illegible(night) {
        Some("annotations.csv non si può leggere: non lo sovrascrivo.")
    } else {
        None
    }
}

/// Perché sulle anomalie di questa sessione non si può decidere.
pub(crate) fn not_decidable(night: &Night) -> Option<&'static str> {
    if !matches!(night.summary.source, Source::Folder(_)) {
        Some("Per decidere sulle anomalie estrai prima l'archivio.")
    } else if night.summary.state == State::Interrupted {
        Some("Anomalie non disponibili per una sessione interrotta.")
    } else if let Some(reason) = not_annotatable(night) {
        Some(reason)
    } else {
        anomalies_lost(night).then_some("anomalies.csv non si può leggere: non lo sovrascrivo.")
    }
}

pub(crate) fn anomalies_lost(night: &Night) -> bool {
    night.discarded_partial || night.unreadable.iter().any(|f| f == "anomalies.csv")
}

#[derive(Serialize)]
pub struct Anomalie {
    /// Da decidere e confermate, in ordine di ora.
    pub proposte: Vec<Anomalia>,
    pub scartate: Vec<Anomalia>,
    pub rumore: Vec<Rumore>,
    /// Una parte dei dati o degli eventi non si legge: possono mancare proposte.
    pub incompleta: bool,
    /// `None` se ciò che non si legge non permette di saperlo.
    pub da_decidere: Option<usize>,
    pub confermate: Option<usize>,
    pub tratti_rumore: Option<usize>,
    pub rumore_totale: Option<String>,
    pub sola_lettura: Option<String>,
    /// Perché il rumore non è stato scritto.
    pub errore: Option<String>,
    pub annotazioni: Vec<Annotazione>,
}

#[derive(Serialize)]
pub struct Anomalia {
    pub segnale: Signal,
    /// L'inizio in nanosecondi, come testo: la pagina lo rimanda identico.
    pub inizio: String,
    pub ora: String,
    pub nome: &'static str,
    pub valore: Option<String>,
    pub mediana: Option<String>,
    /// "Da decidere", "Confermata a mano" o "Scartata".
    pub stato: &'static str,
    /// Dove sta sul grafico, `[ms, valore]`; `None` se la regola non la propone.
    pub punto: Option<[f64; 2]>,
    /// La fine del tratto, se c'è; la usa la tabella unica.
    #[serde(skip)]
    pub fine_ns: Option<i64>,
}

#[derive(Serialize)]
pub struct Rumore {
    pub inizio: String,
    pub fine: String,
    pub durata: String,
    pub origine: String,
}

/// I tratti di rumore segnati negli eventi. Senza sapere dove finisce, non c'è tratto.
pub(crate) fn noise(night: &Night) -> Vec<(i64, i64)> {
    anomaly_invalid(night)
        .iter()
        .filter(|s| reason(s.open) == "noise")
        .filter_map(|s| Some((s.from, s.end.filter(|&end| end > s.from)?)))
        .collect()
}

/// Se il tratto `[start, end)` è già tra le righe di rumore. Basta che si sovrappongano:
/// in una copia di una copia gli orari ricalcolati non coincidono con quelli scritti.
pub(crate) fn noted_noise(night: &Night, start: i64, end: i64) -> bool {
    let mut notes = night.annotations.iter().filter(|n| n.kind == "noise");
    notes.any(|n| {
        n.start_ns == start || n.start_ns <= end && n.end_ns.unwrap_or(n.start_ns) >= start
    })
}

/// Un'anomalia confermata a mano, tra le annotazioni.
pub(crate) fn confirmed_anomaly(note: &Note) -> bool {
    note.quality == "confirmed" && Signal::from_kind(&note.kind).is_some()
}

/// Quanto dura un tratto, se se ne sa la fine.
pub(crate) fn lasted(start: i64, end: Option<i64>) -> Option<i64> {
    end.map(|end| end.saturating_sub(start).max(0))
}

/// Il rumore: quello scritto e quello degli eventi che manca nel file. Inizio, fine e
/// origine, in ordine di ora.
pub(crate) fn noise_tracts(night: &Night) -> Vec<(i64, Option<i64>, String)> {
    let mut tracts: Vec<(i64, Option<i64>, String)> = night
        .annotations
        .iter()
        .filter(|n| n.kind == "noise")
        .map(|n| (n.start_ns, n.end_ns, origin(&n.quality)))
        .collect();
    for (start, end) in noise(night) {
        if !noted_noise(night, start, end) {
            tracts.push((start, Some(end), origin("automatic")));
        }
    }
    tracts.sort_by_key(|t| t.0);
    tracts
}

pub(crate) fn anomalies(night: &Night, error: Option<String>) -> Anomalie {
    let zone = &night.summary.zone;
    let mut confirmed: Vec<&Note> = night
        .annotations
        .iter()
        .filter(|n| confirmed_anomaly(n))
        .collect();
    let mut discarded: Vec<(Signal, i64)> = night
        .discarded
        .iter()
        .filter_map(|(kind, start)| Some((Signal::from_kind(kind)?, *start)))
        .collect();
    let unit = |signal| if signal == Signal::Hr { "bpm" } else { "ms" };
    let item = |signal: Signal, start: i64, end, valore, mediana, punto| Anomalia {
        fine_ns: end,
        segnale: signal,
        inizio: start.to_string(),
        ora: hms(zone, start),
        nome: match signal {
            Signal::Hr => "Battito",
            Signal::Rr => "R-R",
            Signal::Rmssd => "HRV - RMSSD",
        },
        valore,
        mediana,
        stato: "Da decidere",
        punto,
    };
    // Di una riga del file restano solo i testi.
    let written = |signal, start, note: &Note| {
        let (valore, mediana) = match note.text.split_once(", mediana ") {
            Some((valore, mediana)) => (Some(valore.into()), Some(mediana.into())),
            None => (Some(note.text.clone()).filter(|t| !t.is_empty()), None),
        };
        item(signal, start, note.end_ns, valore, mediana, None)
    };
    let (mut proposte, mut scartate) = (Vec::new(), Vec::new());
    for p in find(night) {
        let text = |v: f64| Some(format!("{} {}", v.round(), unit(p.signal)));
        let point = Some([(p.at_ns / 1_000_000) as f64, p.value]);
        let (value, median) = (text(p.value), text(p.median));
        let mut found = item(p.signal, p.start_ns, p.end_ns, value, median, point);
        let same = |n: &&Note| n.kind == p.signal.kind() && n.start_ns == p.start_ns;
        let kept = confirmed.iter().position(same);
        let gone = discarded.iter().position(|&d| d == (p.signal, p.start_ns));
        if let Some(at) = gone {
            discarded.remove(at);
        }
        if let Some(at) = kept {
            confirmed.remove(at);
            found.stato = "Confermata a mano";
            proposte.push(found);
        } else if gone.is_some() {
            found.stato = "Scartata";
            scartate.push(found);
        } else {
            proposte.push(found);
        }
    }
    // Ciò che è scritto resta in tabella anche se la regola non lo propone più.
    for note in confirmed {
        if let Some(signal) = Signal::from_kind(&note.kind) {
            let mut found = written(signal, note.start_ns, note);
            found.stato = "Confermata a mano";
            proposte.push(found);
        }
    }
    for (signal, start) in discarded {
        let mut found = item(signal, start, None, None, None, None);
        found.stato = "Scartata";
        scartate.push(found);
    }
    for list in [&mut proposte, &mut scartate] {
        list.sort_by_key(|a| a.inizio.parse::<i64>().unwrap_or_default());
    }

    let tracts = noise_tracts(night);
    let total: i64 = tracts.iter().filter_map(|t| lasted(t.0, t.1)).sum();
    let rumore: Vec<Rumore> = tracts
        .iter()
        .map(|t| Rumore {
            inizio: hms(zone, t.0),
            fine: t.1.map_or_else(|| "-".into(), |end| hms(zone, end)),
            durata: lasted(t.0, t.1).map_or_else(|| "-".into(), duration),
            origine: t.2.clone(),
        })
        .collect();

    let notes_known =
        !night.annotations_partial && !night.unreadable.iter().any(|f| f == "annotations.csv");
    let waiting = proposte.iter().filter(|a| a.stato == "Da decidere").count();
    // Il rumore viene dagli eventi; l'ECG non entra nella ricerca.
    let events_lost = events_lost(night);
    let incompleta = events_lost || night.lost.iter().any(|l| l.chart != "ecg");
    // Le confermate stanno nelle annotazioni; quante restano da decidere dipende dai dati.
    Anomalie {
        da_decidere: (notes_known && !incompleta && !anomalies_lost(night)).then_some(waiting),
        confermate: notes_known.then_some(proposte.len() - waiting),
        incompleta,
        tratti_rumore: (!events_lost).then_some(rumore.len()),
        rumore_totale: (!events_lost && !rumore.is_empty()).then(|| duration(total)),
        proposte,
        scartate,
        rumore,
        sola_lettura: not_decidable(night).map(String::from),
        errore: error,
        annotazioni: notes(night),
    }
}

/// La tabella delle annotazioni.
pub(crate) fn notes(night: &Night) -> Vec<Annotazione> {
    let zone = &night.summary.zone;
    night
        .annotations
        .iter()
        .map(|n| Annotazione {
            id: n.id,
            inizio: hms(zone, n.start_ns),
            fine: n.end_ns.map(|ns| hms(zone, ns)),
            tipo: kind(&n.kind),
            codice: n.kind.clone(),
            nota: Some(n.text.clone()).filter(|text| !text.is_empty()),
            origine: origin(&n.quality),
            modificabile: n.quality == "manual",
        })
        .collect()
}

/// Inizio e fine di un'annotazione scritta nel modulo. `chosen` sono i millisecondi
/// scelti sui grafici: valgono se segnano l'ora scritta. Di `old`, un'ora lasciata come
/// è mostrata resta la stessa al nanosecondo.
pub(crate) fn note_times(
    night: &Night,
    old: Option<&Note>,
    inizio: &str,
    fine: &str,
    chosen: (Option<i64>, Option<i64>),
) -> Result<(i64, Option<i64>), String> {
    let zone = &night.summary.zone;
    let (first, last) = bounds(night);
    let outside = || "L'ora non è nella notte registrata.".to_string();
    // La prima volta da `from` in poi, dentro la notte.
    let typed = |from, text| {
        let found = first_at(zone, from, clock(text)?).filter(|&ns| ns <= last);
        found.ok_or_else(outside)
    };
    let shown = |ns: &i64, text: &str| hms(zone, *ns) == text;
    let exact = |ms: Option<i64>, text: &str| {
        let ns = ms?.checked_mul(1_000_000)?;
        ((first..=last).contains(&ns) && shown(&ns, text)).then_some(ns)
    };
    let kept = old.map(|n| n.start_ns).filter(|ns| shown(ns, inizio));
    let start = match exact(chosen.0, inizio).or(kept) {
        Some(ns) => ns,
        None => typed(first, inizio)?,
    };
    if fine.is_empty() {
        return Ok((start, None));
    }
    if let Some(end) = exact(chosen.1, fine).filter(|&end| end > start) {
        return Ok((start, Some(end)));
    }
    // Con le stesse due ore scritte, una fine di prima resta solo se l'inizio è quello.
    let same = old
        .and_then(|n| n.end_ns)
        .filter(|end| shown(end, fine) && *end > start && (kept.is_some() || !shown(&start, fine)));
    if let Some(end) = same {
        return Ok((start, Some(end)));
    }
    let second = start - start.rem_euclid(SECOND);
    let end = typed(second, fine)?;
    if end == second {
        return Err("La fine è uguale all'inizio: lasciala vuota per un istante.".into());
    }
    Ok((start, Some(end)))
}

/// Il collegamento dell'ultimo dato registrato fino a `ns`; se manca, del primo.
pub(crate) fn segment_at(night: &Night, ns: i64) -> String {
    let points = night.hr.iter().chain(&night.rr).map(|p| (p.ns, p.segment));
    let data = points.chain(night.ecg.iter().map(|b| (b.ns, b.segment)));
    let last = data.clone().filter(|d| d.0 <= ns).max_by_key(|d| d.0);
    let found = last.or_else(|| data.min_by_key(|d| d.0));
    found.map_or(1, |d| d.1).to_string()
}

pub fn detail(night: &Night) -> Detail {
    let zone = &night.summary.zone;
    let (start, end) = bounds(night);
    let name = zone.iana_name().map(String::from);
    let summary = &night.summary;
    let interrupted = summary.state == State::Interrupted;
    let count = summary.interruptions.count;
    let total = summary.interruptions.total_ns;
    let unreadable: BTreeSet<&str> = night
        .unreadable
        .iter()
        .chain(&summary.unreadable)
        .map(String::as_str)
        .collect();
    let events_lost = events_lost(night);
    let mut states = states(night, &unreadable).into_iter();
    let first = states.next().unwrap_or(Avviso {
        titolo: "Completata".into(),
        testo: String::new(),
    });
    let warn = interrupted || summary.state == State::WriteError || !unreadable.is_empty();
    let beats = night.hr.iter().map(|p| p.value).sum::<f64>() / night.hr.len() as f64;
    Detail {
        nome: summary.name.clone(),
        stato: match summary.state {
            State::WriteError => "Chiusa per errore di scrittura",
            State::Interrupted => "Interrotta",
            _ => "Completata",
        }
        .into(),
        titolo: first.titolo,
        testo: first.testo,
        livello: if warn { "warn" } else { "info" },
        altri: states.collect(),
        ultimo_dato: interrupted.then(|| {
            format!(
                "Ultimo dato scritto: {}. Nessuna curva, evento o annotazione dopo.",
                hms(zone, end)
            )
        }),
        durata: summary
            .start_ns
            .zip(summary.end_ns)
            .filter(|_| !interrupted)
            .map(|(start, end)| duration(end.saturating_sub(start).max(0))),
        battito_medio: (!night.hr.is_empty()).then(|| beats.round() as u32),
        // Con eventi illeggibili anche il conteggio è parziale.
        interruzioni: (!events_lost).then_some(count),
        in_totale: total.filter(|_| count > 0 && !events_lost).map(duration),
        fascia: summary.device.clone(),
        eventi: events(night),
        chiave: key(summary),
        non_annotabile: not_annotatable(night),
        annotazioni_illeggibili: notes_illegible(night),
        annotazioni: notes(night),
        giorno: days(&zoned(zone, start), &zoned(zone, end)),
        data: zoned(zone, start).strftime("%d/%m/%Y").to_string(),
        inizio: hms(zone, start),
        fine: hms(zone, end),
        // Il fuso ricavato dallo scarto non ha un nome.
        fuso: name.unwrap_or_else(|| format!("UTC{}", zoned(zone, start).strftime("%:z"))),
    }
}

const MONTHS: [&str; 12] = [
    "gennaio",
    "febbraio",
    "marzo",
    "aprile",
    "maggio",
    "giugno",
    "luglio",
    "agosto",
    "settembre",
    "ottobre",
    "novembre",
    "dicembre",
];

/// "15-16 gennaio 2026", con mese e anno ripetuti solo se cambiano.
pub(crate) fn days(start: &ZonedDateTime, end: &ZonedDateTime) -> String {
    let month = |t: &ZonedDateTime| MONTHS[(t.month() - 1) as usize];
    let full = |t: &ZonedDateTime| format!("{} {} {}", t.day(), month(t), t.year());
    if start.date() == end.date() {
        full(start)
    } else if (start.year(), start.month()) == (end.year(), end.month()) {
        format!("{}-{}", start.day(), full(end))
    } else if start.year() == end.year() {
        format!("{} {} - {}", start.day(), month(start), full(end))
    } else {
        format!("{} - {}", full(start), full(end))
    }
}

/// Durata con le unità, come in `app.js`: "6 min 12 s", "1 h 12 min 44 s".
pub(crate) fn duration(ns: i64) -> String {
    let seconds = ns / SECOND;
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    let mut text = format!("{} s", seconds % 60);
    if hours > 0 || minutes > 0 {
        text = format!("{minutes} min {text}");
    }
    if hours > 0 {
        text = format!("{hours} h {text}");
    }
    text
}

/// L'ora del giorno, `hh:mm:ss`.
pub(crate) fn hms(zone: &TimeZone, ns: i64) -> String {
    zoned(zone, ns).strftime("%H:%M:%S").to_string()
}

pub fn chart(
    night: &Night,
    from_ns: i64,
    to_ns: i64,
    columns: usize,
    hrv: Metric,
    screened: bool,
) -> Chart {
    let none = Averages::default();
    draw(night, from_ns, to_ns, columns, hrv, screened, none)
}

/// Tutta la notte, con le medie mobili: battito e R-R su `seconds` centrati, HRV
/// su `windows` finestre, 3 o 5.
pub fn average(
    night: &Night,
    columns: usize,
    hrv: Metric,
    screened: bool,
    seconds: u32,
    windows: usize,
) -> Chart {
    let (from, to) = bounds(night);
    let average = Averages {
        hr: Some(seconds),
        rr: Some(seconds),
        hrv: Some(windows),
    };
    draw(night, from, to, columns, hrv, screened, average)
}

/// Tutta la notte per le anomalie di `signal`: l'originale, la mediana mobile al posto
/// della media, le interruzioni e i tratti non validi con il rumore. Dell'R-R restano
/// gli accettati.
pub fn anomaly_chart(night: &Night, signal: Signal, columns: usize) -> Chart {
    let (from, to) = bounds(night);
    let mut chart = draw(
        night,
        from,
        to,
        columns,
        Metric::Rmssd,
        true,
        Averages::default(),
    );
    let grid = Grid::new(from, to, columns);
    if signal == Signal::Rr {
        let accepted = grid
            .inside(&night.rr, |p| p.ns)
            .iter()
            .filter(|p| !night.rr_rejected.contains(&p.ns));
        chart.rr = grid.curve(
            accepted.map(|p| (p.ns, p.value, p.value, p.segment)),
            silent,
        );
    }
    let mut medians = Vec::new();
    let mut id = 0;
    for tract in series(night, signal) {
        id += 1;
        for sample in tract {
            match sample.median {
                Some(median) => medians.push((sample.at, median, median, id)),
                // Dove la mediana manca la linea si spezza.
                None => id += 1,
            }
        }
    }
    let curve = grid.curve(medians.into_iter(), |_, _| false);
    let mut media = Media::default();
    match signal {
        Signal::Hr => media.battito = curve,
        Signal::Rr => media.rr = curve,
        Signal::Rmssd => media.hrv = curve,
    }
    chart.media = Some(media);
    // Le annotazioni non si disegnano: le proposte hanno i loro cerchi.
    chart.segni.retain(|s| s.tipo != "annotazione");
    // I tratti non validi si spostano dagli orari degli eventi a quelli veri.
    for span in anomaly_invalid(night) {
        let event = span.open.ns / 1_000_000;
        let mut marks = chart.segni.iter_mut();
        if let Some(mark) = marks.find(|m| m.tipo == "non_valido" && m.da_ms == event) {
            mark.da_ms = span.from / 1_000_000;
            mark.a_ms = span.end.map(|ns| ns / 1_000_000);
            if reason(span.open) == "noise" {
                mark.testo = "Rumore (automatico)".into();
            }
        }
    }
    chart
}

/// Come [`chart`], con le medie mobili di `average`.
pub fn draw(
    night: &Night,
    from_ns: i64,
    to_ns: i64,
    columns: usize,
    hrv: Metric,
    screened: bool,
    average: Averages,
) -> Chart {
    let grid = Grid::new(from_ns, to_ns, columns);
    let point = |p: &Point| (p.ns, p.value, p.value, p.segment);
    let bucket = |b: &Bucket| (b.ns, f64::from(b.min), f64::from(b.max), b.segment);
    let hr = grid.inside(&night.hr, |p| p.ns).iter().map(point);
    let rr = grid.inside(&night.rr, |p| p.ns).iter().map(point);
    let ecg = grid.inside(&night.ecg, |b| b.ns).iter().map(bucket);
    let gaps = interruptions(night);
    let mut finestre = windows(night, &grid, screened, &gaps);
    let values = |list: &[Finestra]| -> Vec<(i64, i64, f64)> {
        list.iter()
            .filter_map(|w| {
                let value = w.value(hrv)?;
                Some((w.da_ms * 1_000_000, w.a_ms * 1_000_000, value))
            })
            .collect()
    };
    let valued = values(&finestre);
    let media = (average != Averages::default()).then(|| {
        let invalid = spans(night, "invalid_data_start", "invalid_data_end");
        let mean = |points, seconds: Option<u32>| {
            seconds.map_or_else(Curva::default, |seconds| {
                let half = i64::from(seconds) * SECOND / 2;
                moving_average(&grid, points, half, &invalid)
            })
        };
        Media {
            battito: mean(&night.hr, average.hr),
            rr: mean(&night.rr, average.rr),
            // Anche le finestre fuori dall'intervallo entrano nella media.
            hrv: average.hrv.map_or_else(Curva::default, |count| {
                let (from, to) = bounds(night);
                let all = Grid::new(from, to, columns);
                let valued = values(&windows(night, &all, screened, &gaps));
                hrv_curve(&grid, &all, &valued, &gaps, &invalid, count / 2)
            }),
        }
    });
    let original_hrv = hrv_curve(&grid, &grid, &valued, &gaps, &[], 0);
    // La tabella mostra numeri interi; la curva no.
    for w in &mut finestre {
        for value in [&mut w.rr_medio, &mut w.sdrr, &mut w.rmssd, &mut w.pnn50] {
            *value = value.map(f64::round);
        }
    }
    Chart {
        da_ms: grid.from / 1_000_000,
        a_ms: grid.to / 1_000_000,
        tacche: ticks(&night.summary.zone, grid.from, grid.to),
        battito: grid.curve(hr, silent),
        rr: grid.curve(rr, silent),
        hrv: original_hrv,
        ecg: grid.curve(ecg, |before, ns| ns - before > 3 * SECOND),
        ecg_originale: false,
        segni: marks(night, &grid),
        finestre,
        nota_rr_medio: "da R-R grezzi",
        nota_hrv: if screened {
            "R-R filtrati (candidati). Battiti NN non verificati. Non per diagnosi."
        } else {
            "R-R grezzi. Battiti NN non verificati. Non per diagnosi."
        },
        media,
    }
}

/// Per ogni punto di `grid` la media di quelli del suo tratto a non più di `half`,
/// anche fuori dall'intervallo. Un tratto
/// finisce dove finisce quello della curva originale e a ogni tratto non valido,
/// i cui punti non hanno media. Il costo cresce in modo lineare con i punti.
fn moving_average(grid: &Grid, points: &[Point], half: i64, invalid: &[Span]) -> Curva {
    let mut means = Vec::new();
    let from = grid.from.saturating_sub(half);
    let wide = Grid::new(from, grid.to.saturating_add(half), 1);
    let tracts = tracts(wide.inside(points, |p| p.ns), invalid);
    for (tract, id) in tracts.iter().zip(0..) {
        let (mut low, mut high, mut sum) = (0, 0, 0.0);
        for p in tract {
            while high < tract.len() && tract[high].ns - p.ns <= half {
                sum += tract[high].value;
                high += 1;
            }
            while p.ns - tract[low].ns > half {
                sum -= tract[low].value;
                low += 1;
            }
            let mean = sum / (high - low) as f64;
            if (grid.from..=grid.to).contains(&p.ns) {
                means.push((p.ns, mean, mean, id));
            }
        }
    }
    grid.curve(means.into_iter(), |_, _| false)
}

/// I tratti che media e mediana mobile non attraversano: finiscono a un cambio di
/// collegamento, dopo più di 4 s senza punti e a ogni tratto di `invalid`, i cui punti
/// restano fuori.
pub(crate) fn tracts<'a>(points: &'a [Point], invalid: &[Span]) -> Vec<Vec<&'a Point>> {
    let mut tracts: Vec<Vec<&Point>> = Vec::new();
    // Quanti tratti non validi sono già iniziati, e quanti al punto di prima.
    let (mut started, mut before) = (0, None::<(&Point, usize)>);
    for p in points {
        while invalid.get(started).is_some_and(|s| s.from <= p.ns) {
            started += 1;
        }
        let excluded = started
            .checked_sub(1)
            .is_some_and(|i| p.ns < invalid[i].excluded_until());
        if excluded {
            before = None;
            continue;
        }
        let same = before.is_some_and(|(at, count)| {
            count == started && at.segment == p.segment && !silent(at.ns, p.ns)
        });
        if !same {
            tracts.push(Vec::new());
        }
        if let Some(tract) = tracts.last_mut() {
            tract.push(p);
        }
        before = Some((p, started));
    }
    tracts
}

/// La curva HRV di finestre `(inizio, fine, valore)`, ognuna mediata con le `side`
/// prima e dopo del suo tratto: con 0 è la curva originale. Si disegna in `grid`, ma
/// tratti e medie sono quelli di `all`: ingrandendo i valori non cambiano. Una finestra
/// che tocca un tratto di `invalid` non ha valore e spezza il tratto.
fn hrv_curve(
    grid: &Grid,
    all: &Grid,
    windows: &[(i64, i64, f64)],
    gaps: &[Span],
    invalid: &[Span],
    side: usize,
) -> Curva {
    let short = |g: &Grid| g.to - g.from < HRV_WINDOW_NS;
    let inside = |ns: i64| (grid.from..=grid.to).contains(&ns);
    let shown = windows
        .iter()
        .copied()
        .filter(|&(from, to, _)| short(all) || (all.from..=all.to).contains(&middle(from, to)));
    let tracts = window_tracts(shown, gaps, invalid, short(all));
    let mut points = Vec::new();
    // Ogni linea piatta è un tratto a sé.
    let mut line = 0;
    for (tract, id) in tracts.iter().zip(0..) {
        for (i, &(from, to, _)) in tract.iter().enumerate() {
            let near = &tract[i.saturating_sub(side)..(i + side + 1).min(tract.len())];
            let mean = near.iter().map(|w| w.2).sum::<f64>() / near.len() as f64;
            if !short(grid) {
                let at = middle(from, to);
                if inside(at) {
                    points.push((at, mean, mean, id));
                }
            } else if to > grid.from && from < grid.to {
                // Una linea piatta, tagliata ai bordi.
                line += 1;
                let ends = [from, to].map(|ns| ns.clamp(grid.from, grid.to));
                points.extend(ends.map(|ns| (ns, mean, mean, line)));
            }
        }
    }
    grid.curve(points.into_iter(), |_, _| false)
}

/// Il punto di una finestra sta a metà.
pub(crate) fn middle(from: i64, to: i64) -> i64 {
    (from / 1_000_000 + to / 1_000_000) / 2 * 1_000_000
}

/// I tratti di finestre `(inizio, fine, valore)` di fila. Con `short` ognuna è un tratto
/// a sé.
pub(crate) fn window_tracts(
    windows: impl Iterator<Item = (i64, i64, f64)>,
    gaps: &[Span],
    invalid: &[Span],
    short: bool,
) -> Vec<Vec<(i64, i64, f64)>> {
    let mut tracts: Vec<Vec<(i64, i64, f64)>> = Vec::new();
    let mut before = None;
    for (from, to, value) in windows {
        let at = middle(from, to);
        if touches(invalid, from, to) {
            before = None;
            continue;
        }
        // Tra due finestre di fila i punti distano 5 minuti, con un secondo di margine.
        let broken = short || before.is_none_or(|b| at - b > 301 * SECOND || touches(gaps, b, at));
        if broken {
            tracts.push(Vec::new());
        }
        if let Some(tract) = tracts.last_mut() {
            tract.push((from, to, value));
        }
        before = Some(at);
    }
    tracts
}

/// Più di 4 s senza battiti o R-R: la curva si spezza.
fn silent(before: i64, ns: i64) -> bool {
    ns - before > 4 * SECOND
}

/// Mette in `chart` i campioni originali al posto della panoramica, senza ridurli.
pub fn original_ecg(chart: &mut Chart, from_ns: i64, to_ns: i64, samples: &[Point]) {
    // Una colonna per nanosecondo: nessun campione si unisce a un altro.
    let grid = Grid {
        from: from_ns,
        to: to_ns.max(from_ns.saturating_add(1)),
        columns: usize::try_from(to_ns.saturating_sub(from_ns).max(1)).unwrap_or(usize::MAX),
    };
    let points = samples.iter().map(|p| (p.ns, p.value, p.value, p.segment));
    chart.ecg = grid.curve(points, |before, ns| ns - before > 50_000_000);
    chart.ecg_originale = true;
}

/// Da un evento che apre al successivo che chiude.
pub(crate) struct Span<'a> {
    pub(crate) open: &'a EventRow,
    /// L'ora di `open`, salvo per il rumore nella ricerca delle anomalie.
    pub(crate) from: i64,
    /// Senza chiusura, la fine della notte; `None` se con gli eventi persi non si sa.
    pub(crate) end: Option<i64>,
    pub(crate) close: Option<&'a EventRow>,
}

impl Span<'_> {
    /// Il primo istante che non è più nel tratto: chiuso, la sua fine; mai chiuso,
    /// nessuno; con la fine ignota solo l'istante d'inizio è nel tratto.
    fn excluded_until(&self) -> i64 {
        match self.end {
            Some(end) if self.close.is_some() => end,
            Some(_) => i64::MAX,
            None => self.from + 1,
        }
    }
}

pub(crate) fn spans<'a>(night: &'a Night, open: &str, close: &str) -> Vec<Span<'a>> {
    let mut spans: Vec<Span> = Vec::new();
    let mut current = None;
    let events_lost = events_lost(night);
    let open_end = (!events_lost).then(|| bounds(night).1);
    let span = |open: &'a EventRow, close: Option<&'a EventRow>| Span {
        open,
        from: open.ns,
        end: close.map(|e| e.ns).or(open_end),
        close,
    };
    for event in &night.events {
        if event.name == open {
            // Con eventi persi la chiusura di prima può mancare: quel tratto resta un istante.
            if events_lost {
                spans.extend(current.take().map(|open| span(open, None)));
            }
            current.get_or_insert(event);
        } else if event.name == close {
            spans.extend(current.take().map(|open| span(open, Some(event))));
        }
    }
    spans.extend(current.map(|open| span(open, None)));
    spans
}

pub(crate) fn interruptions(night: &Night) -> Vec<Span<'_>> {
    spans(night, "disconnected", "connected")
}

fn touches(spans: &[Span], from: i64, to: i64) -> bool {
    spans
        .iter()
        .any(|s| s.from < to && s.end.unwrap_or(s.from) > from)
}

/// Quanto un evento di qualità può essere scritto dopo l'istante che descrive.
const LATE_NS: i64 = 20 * SECOND;

/// L'istante vero di un evento di qualità, `since_unix_ns`, spostato come la copia, che
/// non lo riscrive. Se manca, o segue l'evento, vale l'ora dell'evento. In una copia anche
/// se lo precede di troppo: succede in una copia di una copia, dove lo scarto di prima
/// non si sa più. In un originale è esatto, anche dopo una lunga sospensione.
fn since(night: &Night, event: &EventRow) -> i64 {
    let mut fields = event.detail.split(';').map(str::trim);
    let written = fields.find_map(|f| f.strip_prefix("since_unix_ns="));
    written
        .and_then(|text| text.parse::<i64>().ok())
        .and_then(|ns| ns.checked_add(night.summary.shift_ns))
        .filter(|&ns| {
            let late = event.ns.saturating_sub(ns);
            ns <= event.ns && (night.summary.shift_ns == 0 || late <= LATE_NS)
        })
        .unwrap_or(event.ns)
}

/// I tratti non validi per le anomalie, agli orari veri qualunque sia il motivo.
pub(crate) fn anomaly_invalid(night: &Night) -> Vec<Span<'_>> {
    let mut invalid = spans(night, "invalid_data_start", "invalid_data_end");
    for span in &mut invalid {
        span.from = since(night, span.open);
        if let Some(close) = span.close {
            span.end = Some(since(night, close));
        }
    }
    invalid
}

/// Le finestre che toccano l'intervallo. I valori filtrati valgono solo se usabili.
fn windows(night: &Night, grid: &Grid, screened: bool, gaps: &[Span]) -> Vec<Finestra> {
    let zone = &night.summary.zone;
    night
        .hrv
        .iter()
        .filter(|row| row.window_end_ns > grid.from && row.window_start_ns < grid.to)
        .map(|row| {
            let (from, to) = (row.window_start_ns, row.window_end_ns);
            let [sdrr, rmssd, pnn50] = if screened {
                [
                    row.sdnn_candidate_ms,
                    row.rmssd_candidate_ms,
                    row.pnn50_candidate_pct,
                ]
                .map(|value| value.filter(|_| row.usable_heuristic))
            } else {
                [row.sdrr_ms, row.rmssd_rr_ms, row.pnn50_rr_pct]
            };
            let available = if screened {
                row.usable_heuristic
            } else {
                [row.mean_rr_ms, sdrr, rmssd, pnn50]
                    .iter()
                    .any(Option::is_some)
            };
            let reason = if !screened {
                ""
            } else if touches(gaps, from, to) {
                ": interruzione"
            } else if !row.complete_window {
                ": finestra incompleta"
            } else if row.coverage_fraction.is_some_and(|c| c < 0.90) {
                ": copertura sotto il 90 %"
            } else if row.accepted_fraction.is_some_and(|f| f < 0.95) {
                ": troppi R-R segnalati"
            } else {
                ""
            };
            Finestra {
                da_ms: from / 1_000_000,
                a_ms: to / 1_000_000,
                ora: format!("{} - {}", hms(zone, from), hms(zone, to)),
                rr_medio: row.mean_rr_ms,
                sdrr,
                rmssd,
                pnn50,
                copertura: row
                    .coverage_fraction
                    // Per difetto, col margine per 0,57 * 100 = 56,999...
                    .map(|c| format!("{} %", (c * 100.0 + 1e-6).floor())),
                segnalati: row.rr_count.saturating_sub(row.accepted_count),
                valori: if available {
                    "Disponibili".into()
                } else {
                    format!("Non disponibili{reason}")
                },
            }
        })
        .collect()
}

/// Ciò che tocca l'intervallo disegnato.
fn marks(night: &Night, grid: &Grid) -> Vec<Segno> {
    let mut marks = Vec::new();
    let mut add = |tipo, grafico, from: i64, to: Option<i64>, testo: String| {
        if from <= grid.to && to.unwrap_or(from) >= grid.from {
            marks.push(Segno {
                tipo,
                grafico,
                da_ms: from / 1_000_000,
                a_ms: to.map(|ns| ns / 1_000_000),
                testo,
            });
        }
    };
    for s in interruptions(night) {
        add(
            "interruzione",
            None,
            s.open.ns,
            s.end,
            "Interruzione".into(),
        );
    }
    for s in spans(night, "invalid_data_start", "invalid_data_end") {
        add(
            "non_valido",
            None,
            s.open.ns,
            s.end,
            "Dati non validi".into(),
        );
    }
    for n in &night.annotations {
        // Sul grafico la nota; per anomalie e rumore il tipo, non il valore salvato.
        let text = if n.text.is_empty() || matches!(n.quality.as_str(), "confirmed" | "automatic") {
            kind(&n.kind)
        } else {
            n.text.clone()
        };
        add("annotazione", None, n.start_ns, n.end_ns, text);
    }
    // I file cambiano ogni ora dall'inizio della sessione.
    const HOUR: i64 = 3_600 * SECOND;
    let (start, night_end) = (night.summary.start_ns.unwrap_or(0), bounds(night).1);
    for lost in &night.lost {
        let before = i64::try_from(lost.hour).map_or(i64::MAX, |h| h.saturating_mul(HOUR));
        let hour = start.saturating_add(before);
        let from = lost.kept_ns.map_or(hour, |kept| kept.max(hour));
        let to = hour.saturating_add(HOUR).min(night_end);
        if from < to {
            let text = format!("Non disponibile: {}", lost.file);
            add("non_disponibile", Some(lost.chart), from, Some(to), text);
        }
    }
    marks
}

/// Il nome a video di un tipo di annotazione.
pub(crate) fn kind(kind: &str) -> String {
    match kind {
        "awakening" => "Risveglio".into(),
        "movement" => "Movimento".into(),
        "manual" => "Nota".into(),
        "anomaly_hr" => "Anomalia battito".into(),
        "anomaly_rr" => "Anomalia R-R".into(),
        "anomaly_rmssd" => "Anomalia HRV".into(),
        "noise" => "Rumore".into(),
        other => other.into(),
    }
}

/// Il nome a video di un'origine.
fn origin(quality: &str) -> String {
    match quality {
        "manual" => "Manuale".into(),
        "confirmed" => "Confermata a mano".into(),
        "automatic" => "Automatico".into(),
        other => other.into(),
    }
}

/// L'intervallo disegnato e le colonne in cui si riduce.
struct Grid {
    from: i64,
    to: i64,
    columns: usize,
}

impl Grid {
    fn new(from: i64, to: i64, columns: usize) -> Self {
        Grid {
            from,
            to: to.max(from.saturating_add(1)),
            columns: columns.clamp(100, 4000),
        }
    }

    /// Gli elementi dell'intervallo, da un elenco in ordine di ora.
    fn inside<'a, T>(&self, items: &'a [T], ns: impl Fn(&T) -> i64) -> &'a [T] {
        let start = items.partition_point(|item| ns(item) < self.from);
        let end = items.partition_point(|item| ns(item) <= self.to);
        &items[start..end.max(start)]
    }

    fn column(&self, ns: i64) -> i128 {
        let span = i128::from(self.to) - i128::from(self.from);
        let column = (i128::from(ns) - i128::from(self.from)) * self.columns as i128 / span;
        column.min(self.columns as i128 - 1)
    }

    /// Spezza la curva dove `gap` vede un buco tra un punto e il successivo, e a ogni
    /// cambio di collegamento. I punti di una colonna diventano il loro minimo e massimo.
    fn curve(
        &self,
        points: impl Iterator<Item = (i64, f64, f64, u32)>,
        gap: impl Fn(i64, i64) -> bool,
    ) -> Curva {
        let mut curve = Curva::default();
        let mut before: Option<(i64, u32)> = None;
        for (ns, low, high, segment) in points {
            if before.is_none() {
                (curve.basso, curve.alto) = (low, high);
            }
            (curve.basso, curve.alto) = (curve.basso.min(low), curve.alto.max(high));
            let broken = before.is_none_or(|(at, link)| link != segment || gap(at, ns));
            if broken {
                curve.tratti.push(Vec::new());
            }
            if let Some(tratto) = curve.tratti.last_mut() {
                let same =
                    !broken && before.is_some_and(|(at, _)| self.column(at) == self.column(ns));
                match tratto.last_mut() {
                    Some(point) if same => {
                        point[1] = point[1].min(low);
                        point[2] = point[2].max(high);
                    }
                    _ => tratto.push([(ns / 1_000_000) as f64, low, high]),
                }
            }
            before = Some((ns, segment));
        }
        curve
    }
}
