//! L'area Shift: l'anteprima della copia e il controllo prima di crearla. Legge soltanto.

use crate::package;
use crate::sessions::{scan, State, Summary};
use crate::shift::folder_name;
use crate::source::Source;
use crate::view::{days, duration, hms, zoned};
use jiff::civil::DateTime;
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::Timestamp;
use serde::Serialize;
use serde_json::Value;
use std::io::Read as _;
use std::path::PathBuf;

const SECOND: i64 = 1_000_000_000;
/// Il formato del campo "Nuovo orario di inizio".
const FIELD: &str = "%d/%m/%Y, %H:%M:%S";

/// Ciò che la schermata mostra; `None` è "non disponibile".
#[derive(Debug, Serialize)]
pub struct Anteprima {
    /// `pronta`, `data_non_valida`, `scarto_zero`, `interrotta`, `non_completata` o `zip`.
    pub stato: &'static str,
    /// La cartella della sessione: la pagina la rimanda con la richiesta di copia.
    pub chiave: String,
    pub giorno: String,
    pub sessione: String,
    pub stato_sessione: &'static str,
    pub durata: Option<String>,
    pub fascia: String,
    /// Il fuso del computer.
    pub fuso: String,
    /// L'inizio attuale, come va scritto nel campo.
    pub campo: String,
    pub inizio: Option<String>,
    pub fine: Option<String>,
    pub nuovo_inizio: Option<String>,
    pub nuova_fine: Option<String>,
    pub scarto: Option<String>,
    /// Il nome della nuova cartella, senza l'eventuale `-2`.
    pub cartella: Option<String>,
    /// Lo scarto scritto nella sessione, se è già una copia, e la somma con il nuovo.
    pub gia_applicato: Option<String>,
    pub in_totale: Option<String>,
    #[serde(skip)]
    pub offset_ns: Option<i64>,
}

/// Che cosa diventa la sessione con uno scarto di `offset_s`; `None` è "non disponibile".
#[derive(Debug, Serialize)]
pub struct OffsetPreview {
    pub nuovo_inizio: Option<String>,
    pub nuova_fine: Option<String>,
    /// Lo scarto scritto nella sessione, se è già una copia, e la somma con il nuovo.
    pub gia_applicato: Option<String>,
    pub in_totale: Option<String>,
    /// Il nome del pacchetto ZIP, senza l'eventuale `-2`.
    pub pacchetto: Option<String>,
}

pub fn offset_preview(summary: &Summary, offset_s: i64) -> OffsetPreview {
    offset_preview_in(&TimeZone::system(), summary, offset_s)
}

pub fn offset_preview_in(zone: &TimeZone, summary: &Summary, offset_s: i64) -> OffsetPreview {
    let offset = offset_s.saturating_mul(SECOND);
    let moved = |ns: Option<i64>| Some(hms(zone, ns?.checked_add(offset)?));
    let previous = applied(summary);
    OffsetPreview {
        nuovo_inizio: moved(summary.start_ns),
        nuova_fine: moved(
            summary
                .end_ns
                .filter(|_| summary.state != State::Interrupted),
        ),
        gia_applicato: previous.map(signed),
        in_totale: previous.map(|p| signed(p.saturating_add(offset))),
        pacchetto: summary
            .start_ns
            .and_then(|ns| ns.checked_add(offset))
            .and_then(|ns| Timestamp::from_nanosecond(ns.into()).ok())
            .map(|start| format!("{}.zip", package::name(start, zone))),
    }
}

/// `text` è `gg/mm/aaaa, hh:mm:ss` nel fuso del computer; `None` è l'inizio attuale.
pub fn preview(summary: &Summary, text: Option<&str>, filtro: bool) -> Anteprima {
    preview_in(&TimeZone::system(), summary, text, filtro)
}

pub fn preview_in(
    zone: &TimeZone,
    summary: &Summary,
    text: Option<&str>,
    filtro: bool,
) -> Anteprima {
    let start = summary.start_ns.unwrap_or(0);
    let interrupted = summary.state == State::Interrupted;
    let end = summary.end_ns.filter(|_| !interrupted);
    let local = |ns: i64| zoned(zone, ns);
    let shown = local(start).strftime(FIELD).to_string();
    let previous = applied(summary);
    let mut preview = Anteprima {
        stato: "pronta",
        chiave: match &summary.source {
            Source::Folder(path) => path.display().to_string(),
            Source::Zip { archive, .. } => archive.display().to_string(),
        },
        giorno: days(&local(start), &local(end.unwrap_or(start))),
        sessione: summary.name.clone(),
        stato_sessione: match summary.state {
            State::Interrupted => "Interrotta",
            State::WriteError => "Chiusa per errore di scrittura",
            _ if previous.is_some() => "Completata, copia",
            _ => "Completata",
        },
        durata: end.map(|end| duration(end.saturating_sub(start).max(0))),
        fascia: summary.device.clone(),
        fuso: zone.iana_name().unwrap_or("del computer").into(),
        campo: shown.clone(),
        inizio: summary.start_ns.map(|ns| hms(zone, ns)),
        fine: end.map(|ns| hms(zone, ns)),
        nuovo_inizio: None,
        nuova_fine: None,
        scarto: None,
        cartella: None,
        gia_applicato: previous.map(signed),
        in_totale: None,
        offset_ns: None,
    };
    preview.stato = match (summary.state, &summary.source) {
        (State::Interrupted, _) => "interrotta",
        (state, _) if state != State::Completed => "non_completata",
        (_, Source::Zip { .. }) => "zip",
        _ => "pronta",
    };
    if preview.stato != "pronta" {
        return preview;
    }

    let text = text.map_or(shown.as_str(), str::trim);
    // Il secondo già mostrato è l'inizio com'è, con le sue frazioni.
    let target = if text == shown {
        Some(start)
    } else {
        parse(zone, text)
    };
    let Some((target, offset)) = target.and_then(|t| Some((t, t.checked_sub(start)?))) else {
        preview.stato = "data_non_valida";
        return preview;
    };
    preview.offset_ns = Some(offset);
    preview.nuovo_inizio = Some(hms(zone, target));
    preview.nuova_fine = end
        .and_then(|end| end.checked_add(offset))
        .map(|ns| hms(zone, ns));
    // Lo scarto a video è tra i secondi mostrati.
    let seconds = if offset == 0 {
        0
    } else {
        target.div_euclid(SECOND) - start.div_euclid(SECOND)
    };
    preview.scarto = Some(signed(seconds.saturating_mul(SECOND)));
    preview.in_totale = previous.map(|p| signed(p.saturating_add(offset)));
    if offset == 0 && !filtro {
        preview.stato = "scarto_zero";
    } else {
        preview.cartella = Some(folder_name(zone, local(target).timestamp()));
    }
    preview
}

/// Prima di creare la copia: la sessione è quella mostrata (`chiave`), sul disco non è
/// cambiata dall'apertura e il testo dà una copia. Torna cartella di partenza e scarto.
pub fn request(
    summary: &Summary,
    chiave: &str,
    text: &str,
    filtro: bool,
) -> Result<(PathBuf, i64), String> {
    request_in(&TimeZone::system(), summary, chiave, text, filtro)
}

pub fn request_in(
    zone: &TimeZone,
    summary: &Summary,
    chiave: &str,
    text: &str,
    filtro: bool,
) -> Result<(PathBuf, i64), String> {
    let preview = preview_in(zone, summary, Some(text), filtro);
    if preview.chiave != chiave {
        return Err("La sessione aperta è cambiata: controlla l'anteprima.".into());
    }
    let (Source::Folder(path), "pronta", Some(offset)) =
        (&summary.source, preview.stato, preview.offset_ns)
    else {
        return Err("Con questi valori la copia non si può creare.".into());
    };
    let now = scan(path, None).ok().and_then(|mut found| found.pop());
    let unchanged = now.is_some_and(|now| {
        now.source == summary.source
            && now.state == summary.state
            && now.start_ns == summary.start_ns
            && now.end_ns == summary.end_ns
    });
    if !unchanged {
        return Err("La sessione è cambiata o non c'è più: riaprila in Consultazione.".into());
    }
    Ok((path.clone(), offset))
}

/// L'istante di `gg/mm/aaaa, hh:mm:ss`; un'ora doppia vale la seconda, come nell'app
/// Swift, e una che non esiste non vale.
fn parse(zone: &TimeZone, text: &str) -> Option<i64> {
    let shape = text.len() == 20
        && text.bytes().enumerate().all(|(i, b)| match i {
            2 | 5 => b == b'/',
            10 => b == b',',
            11 => b == b' ',
            14 | 17 => b == b':',
            _ => b.is_ascii_digit(),
        });
    if !shape {
        return None;
    }
    let number = |from: usize, to: usize| text[from..to].parse::<i8>().ok();
    let time = DateTime::new(
        text[6..10].parse().ok()?,
        number(3, 5)?,
        number(0, 2)?,
        number(12, 14)?,
        number(15, 17)?,
        number(18, 20)?,
        0,
    )
    .ok()?;
    let instant = zone.to_ambiguous_timestamp(time);
    if matches!(instant.offset(), AmbiguousOffset::Gap { .. }) {
        return None;
    }
    i64::try_from(instant.later().ok()?.as_nanosecond()).ok()
}

/// Lo scarto già scritto in `session.json`, quello dell'ultima copia.
fn applied(summary: &Summary) -> Option<i64> {
    let mut json = Vec::new();
    summary
        .source
        .read("session.json", &mut |input| {
            input.take(1024 * 1024).read_to_end(&mut json).map(drop)
        })
        .ok()?;
    let json: Value = serde_json::from_slice(&json).ok()?;
    json["time_shift_offset_ns"].as_str()?.parse().ok()
}

/// Al secondo più vicino, con il segno: "+2 min 30 s".
fn signed(ns: i64) -> String {
    let seconds = ns.saturating_add(SECOND / 2).div_euclid(SECOND);
    let sign = match seconds.signum() {
        1 => "+",
        -1 => "-",
        _ => "",
    };
    format!("{sign}{}", duration(seconds.saturating_abs() * SECOND))
}
