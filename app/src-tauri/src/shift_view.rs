//! Il riquadro Shift: che cosa diventa la sessione con lo scarto scritto. Legge soltanto.

use crate::package;
use crate::sessions::{State, Summary};
use crate::view::{date_time, duration};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::Value;
use std::io::Read as _;

const SECOND: i64 = 1_000_000_000;

/// Che cosa diventa la sessione con uno scarto di `offset_s`; `None` è "non disponibile".
#[derive(Debug, Serialize)]
pub struct OffsetPreview {
    pub inizio: Option<String>,
    pub fine: Option<String>,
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
    let moved = |ns: Option<i64>, by: i64| Some(date_time(zone, ns?.checked_add(by)?));
    let end = summary
        .end_ns
        .filter(|_| summary.state != State::Interrupted);
    let previous = applied(summary);
    OffsetPreview {
        inizio: moved(summary.start_ns, 0),
        fine: moved(end, 0),
        nuovo_inizio: moved(summary.start_ns, offset),
        nuova_fine: moved(end, offset),
        gia_applicato: previous.map(signed),
        in_totale: previous.map(|p| signed(p.saturating_add(offset))),
        pacchetto: summary
            .start_ns
            .and_then(|ns| ns.checked_add(offset))
            .and_then(|ns| Timestamp::from_nanosecond(ns.into()).ok())
            .map(|start| format!("{}.zip", package::name(start, zone))),
    }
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

/// Al secondo più vicino, con il segno e senza le parti a zero: "+2 min 30 s", "+1 h".
fn signed(ns: i64) -> String {
    let seconds = ns.saturating_add(SECOND / 2).div_euclid(SECOND);
    let sign = match seconds.signum() {
        1 => "+",
        -1 => "-",
        _ => "",
    };
    let whole = duration(seconds.saturating_abs() * SECOND);
    let words: Vec<&str> = whole.split(' ').collect();
    let parts: Vec<String> = words
        .chunks(2)
        .filter(|part| seconds == 0 || part[0] != "0")
        .map(|part| part.join(" "))
        .collect();
    format!("{sign}{}", parts.join(" "))
}
