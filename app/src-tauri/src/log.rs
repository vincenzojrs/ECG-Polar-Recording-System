//! La tabella unica di Consultazione: eventi, annotazioni e anomalie in ordine di ora.

use crate::anomalies::Signal;
use crate::event_text;
use crate::night::Night;
use crate::sessions::State;
use crate::view::{self, Annotazione, Anomalia, Famiglia};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Origine {
    Evento,
    #[serde(rename = "A mano")]
    AMano,
    Automatico,
    Suggerita,
    Confermata,
    Scartata,
}

/// Il filtro in cui conta la riga.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Categoria {
    Evento,
    Annotazione,
    Anomalia,
    Scartata,
}

/// Che cosa rimandare a `decide_anomaly`.
#[derive(Debug, Serialize)]
pub struct Proposta {
    pub segnale: Signal,
    /// In nanosecondi, come testo: la pagina lo rimanda identico.
    pub inizio: String,
}

/// Dove segnare l'anomalia: `grafico` è "battito", "rr" o "hrv".
#[derive(Debug, Serialize)]
pub struct Punto {
    pub grafico: &'static str,
    pub ms: i64,
    pub valore: f64,
    /// La fine del tratto, per la larghezza della barretta; manca per un solo valore.
    pub fine_ms: Option<i64>,
}

/// La risposta di `session_log`: le righe, e gli stessi avvisi di `Anomalie`.
#[derive(Debug, Serialize)]
pub struct Registro {
    pub voci: Vec<Voce>,
    /// Perché il rumore non è stato scritto.
    pub errore: Option<String>,
    /// Possono mancare proposte.
    pub incompleta: bool,
    /// Proposte ancora da decidere; `None` se non si può sapere.
    pub da_decidere: Option<usize>,
    /// Eventi o `anomalies.csv` non si leggono: ciò che manca non è zero.
    pub eventi_persi: bool,
    pub scartate_perse: bool,
    pub sola_lettura: Option<String>,
    /// L'elenco com'è dopo la scrittura del rumore.
    pub annotazioni: Vec<Annotazione>,
}

/// Una riga della tabella.
#[derive(Debug, Serialize)]
pub struct Voce {
    /// L'inizio in millisecondi: ordina le righe e porta i grafici lì.
    pub ms: i64,
    pub ora: String,
    pub fine: Option<String>,
    pub voce: String,
    /// Vuoto se non c'è nulla da dire; per un'annotazione è la nota.
    pub dettaglio: String,
    pub origine: Origine,
    pub categoria: Categoria,
    /// Manca agli eventi tecnici, che stanno solo in "Tutto".
    pub famiglia: Option<Famiglia>,
    /// Il segnale di un'anomalia, per il filtro della colonna.
    pub segnale: Option<Signal>,
    /// L'annotazione che si può modificare e rimuovere.
    pub nota: Option<u64>,
    /// Il tipo di `nota` com'è scritto nel file, per il modulo.
    pub codice: Option<String>,
    /// La proposta da confermare o scartare, o la decisione da annullare.
    pub proposta: Option<Proposta>,
    pub punto: Option<Punto>,
}

fn voce(night: &Night, ns: i64, name: &str, origine: Origine, categoria: Categoria) -> Voce {
    Voce {
        ms: ns / 1_000_000,
        ora: view::hms(&night.summary.zone, ns),
        fine: None,
        voce: name.into(),
        dettaglio: String::new(),
        origine,
        categoria,
        famiglia: None,
        segnale: None,
        nota: None,
        codice: None,
        proposta: None,
        punto: None,
    }
}

pub fn table(night: &Night, error: Option<String>) -> Registro {
    let found = view::anomalies(night, error);
    let mut rows = events(night);
    let editable = view::not_annotatable(night).is_none();
    let all = found.proposte.into_iter().chain(found.scartate);
    rows.extend(anomalies(night, all));
    for n in &night.annotations {
        // Il rumore e le anomalie confermate hanno già la loro riga.
        if n.kind == "noise" || view::confirmed_anomaly(n) {
            continue;
        }
        let origin = match n.quality.as_str() {
            "automatic" => Origine::Automatico,
            _ => Origine::AMano,
        };
        let name = view::kind(&n.kind);
        let mut row = voce(night, n.start_ns, &name, origin, Categoria::Annotazione);
        row.famiglia = Some(Famiglia::Tuoi);
        row.fine = n.end_ns.map(|ns| view::hms(&night.summary.zone, ns));
        row.dettaglio = n.text.clone();
        if editable && n.quality == "manual" {
            (row.nota, row.codice) = (Some(n.id), Some(n.kind.clone()));
        }
        rows.push(row);
    }
    rows.sort_by_key(|r| r.ms);
    // Di una sessione interrotta le anomalie non si cercano: non sono zero.
    let interrupted = night.summary.state == State::Interrupted;
    Registro {
        voci: rows,
        errore: found.errore,
        incompleta: found.incompleta,
        da_decidere: found.da_decidere.filter(|_| !interrupted),
        eventi_persi: view::events_lost(night),
        scartate_perse: interrupted || view::anomalies_lost(night),
        sola_lettura: found.sola_lettura,
        annotazioni: view::notes(night),
    }
}

fn anomalies(night: &Night, all: impl Iterator<Item = Anomalia>) -> Vec<Voce> {
    let decidable = view::not_decidable(night).is_none();
    let interrupted = night.summary.state == State::Interrupted;
    all.filter_map(|a| {
        let (origin, category) = match a.stato {
            "Confermata a mano" => (Origine::Confermata, Categoria::Anomalia),
            "Scartata" => (Origine::Scartata, Categoria::Scartata),
            _ => (Origine::Suggerita, Categoria::Anomalia),
        };
        // Di una sessione interrotta resta solo ciò che era già confermato.
        if interrupted && origin != Origine::Confermata {
            return None;
        }
        let ns = a.inizio.parse().ok()?;
        let name = view::kind(a.segnale.kind());
        let mut row = voce(night, ns, &name, origin, category);
        row.famiglia = Some(Famiglia::Rilevati);
        row.segnale = Some(a.segnale);
        row.fine = a.fine_ns.map(|ns| view::hms(&night.summary.zone, ns));
        row.dettaglio = match (a.valore, a.mediana) {
            (Some(value), Some(median)) => format!("{value}, mediana {median}"),
            (value, _) => value.unwrap_or_default(),
        };
        row.punto = a.punto.map(|[ms, valore]| Punto {
            grafico: match a.segnale {
                Signal::Hr => "battito",
                Signal::Rr => "rr",
                Signal::Rmssd => "hrv",
            },
            ms: ms as i64,
            valore,
            fine_ms: a.fine_ns.map(|ns| ns / 1_000_000),
        });
        row.proposta = decidable.then_some(Proposta {
            segnale: a.segnale,
            inizio: a.inizio,
        });
        Some(row)
    })
    .collect()
}

/// Gli eventi, con ogni interruzione e ogni tratto non valido in una riga sola.
fn events(night: &Night) -> Vec<Voce> {
    let gaps = view::interruptions(night);
    let invalid = view::anomaly_invalid(night);
    let row = |ns, name: &str| voce(night, ns, name, Origine::Evento, Categoria::Evento);
    let time = |ns| view::hms(&night.summary.zone, ns);
    let mut rows = Vec::new();
    for s in &gaps {
        let mut found = row(s.from, "Interruzione");
        found.famiglia = Some(Famiglia::Assente);
        found.dettaglio = match (s.close, s.end) {
            (Some(_), Some(end)) => {
                found.fine = Some(time(end));
                let lasted = view::duration(end.saturating_sub(s.from));
                format!("{lasted}, fascia ricollegata da sola")
            }
            (None, Some(_)) => "Fascia non ricollegata".into(),
            _ => "Fine non nota".into(),
        };
        if let Some(why) = event_text::reason(&s.open.detail) {
            found.dettaglio = format!("{}. {}", why.trim_end_matches('.'), found.dettaglio);
        }
        rows.push(found);
    }
    // Il rumore ha una riga sua, con gli orari veri e lo stesso testo scritto o no.
    let noise = view::noise(night);
    for (from, to, _) in view::noise_tracts(night) {
        let mut found = voce(
            night,
            from,
            "Rumore",
            Origine::Automatico,
            Categoria::Evento,
        );
        found.famiglia = Some(Famiglia::Sospetto);
        found.fine = to.map(time);
        if let Some(lasted) = view::lasted(from, to) {
            found.dettaglio = format!("{} di dati non validi", view::duration(lasted));
        }
        rows.push(found);
    }
    for s in invalid
        .iter()
        .filter(|s| !noise.iter().any(|n| n.0 == s.from))
    {
        let mut found = row(s.from, "Segnale non valido");
        found.famiglia = Some(Famiglia::Sospetto);
        found.dettaglio = view::invalid_reason(s.open).into();
        if let (Some(_), Some(end)) = (s.close, s.end) {
            found.fine = Some(time(end));
            let lasted = view::duration(end.saturating_sub(s.from));
            found.dettaglio = format!("{}, {lasted}", found.dettaglio);
        }
        rows.push(found);
    }
    // Un file che serve a due grafici è una voce sola.
    let mut seen = Vec::new();
    for (from, to, lost) in view::lost_tracts(night) {
        if seen.contains(&(from, &lost.file)) {
            continue;
        }
        seen.push((from, &lost.file));
        let mut found = row(from, "File non disponibile");
        found.famiglia = Some(Famiglia::Assente);
        found.fine = Some(time(to));
        found.dettaglio = lost.file.clone();
        rows.push(found);
    }
    // Le altre righe come nella tabella degli eventi; anche le chiusure rimaste sole.
    let closes: Vec<_> = gaps
        .iter()
        .chain(&invalid)
        .filter_map(|s| s.close)
        .collect();
    for (event, shown) in night.events.iter().zip(view::events(night)) {
        let paired = matches!(&*event.name, "disconnected" | "invalid_data_start")
            || closes.iter().any(|&close| std::ptr::eq(close, event));
        if !paired {
            let mut found = row(event.ns, &shown.evento);
            found.dettaglio = shown.dettaglio;
            rows.push(found);
        }
    }
    rows
}
