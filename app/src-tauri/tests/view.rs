//! Intervalli, curve e testi di una notte sintetica in memoria.

mod common;

use common::{info, TempDir};
use polarpap::night::{Bucket, EventRow, HrvRow, Lost, Night, Note, Point};
use polarpap::session::SessionWriter;
use polarpap::sessions::scan;
use polarpap::sessions::{Interruptions, State, Summary};
use polarpap::source::Source;
use polarpap::view::{
    bounds, chart, detail, draw, values as at_cursor, window, Averages, Chart, Curva, Famiglia,
    Metric,
};
use std::io::Write;
use std::process::{Command, Stdio};

const SECOND: i64 = 1_000_000_000;

/// Ora di Roma, per esempio "2026-01-15T22:15:00".
fn at(local: &str) -> i64 {
    let time: jiff::civil::DateTime = local.parse().unwrap();
    let zoned = time.in_tz("Europe/Rome").unwrap();
    i64::try_from(zoned.timestamp().as_nanosecond()).unwrap()
}

/// Sessione completata e senza dati.
fn night(start: i64, end: i64) -> Night {
    Night {
        stamps: Default::default(),
        summary: Summary {
            source: Source::Folder("sintetica".into()),
            name: "sintetica".into(),
            start_ns: Some(start),
            end_ns: Some(end),
            state: State::Completed,
            device: "Polar H10 finta".into(),
            zone: jiff::tz::TimeZone::get("Europe/Rome").unwrap(),
            interruptions: Interruptions {
                count: 0,
                total_ns: Some(0),
            },
            auto_stop_ns: None,
            shift_ns: 0,
            unreadable: Vec::new(),
        },
        hr: Vec::new(),
        rr: Vec::new(),
        rr_rejected: Default::default(),
        ecg: Vec::new(),
        ecg_files: Vec::new(),
        hrv: Vec::new(),
        events: Vec::new(),
        annotations: Vec::new(),
        annotations_file: None,
        annotations_partial: false,
        discarded: vec![],
        discarded_file: None,
        discarded_partial: false,
        unreadable: Vec::new(),
        last_ns: Some(end),
        lost: Vec::new(),
    }
}

fn evening() -> Night {
    night(at("2026-01-15T22:15:00"), at("2026-01-16T05:56:20"))
}

fn point(night: &Night, second: i64, value: f64, segment: u32) -> Point {
    Point {
        ns: night.summary.start_ns.unwrap() + second * SECOND,
        value,
        segment,
    }
}

/// I primi 10 minuti, a 600 colonne.
fn ten_minutes(night: &Night) -> polarpap::view::Chart {
    let start = night.summary.start_ns.unwrap();
    chart(night, start, start + 600 * SECOND, 600, Metric::Rmssd, true)
}

/// Solo i minimi, tratto per tratto.
fn values(curve: &polarpap::view::Curva) -> Vec<Vec<f64>> {
    let lows = |t: &Vec<[f64; 3]>| t.iter().map(|p| p[1]).collect();
    curve.tratti.iter().map(lows).collect()
}

/// Tutta la notte con le medie mobili: battito e R-R su `seconds`, HRV su `windows` finestre.
fn average(
    night: &Night,
    columns: usize,
    hrv: Metric,
    screened: bool,
    seconds: u32,
    windows: usize,
) -> Chart {
    let (from, to) = bounds(night);
    let averages = Averages {
        hr: Some(seconds),
        rr: Some(seconds),
        hrv: Some(windows),
    };
    draw(night, from, to, columns, hrv, screened, averages)
}

#[test]
fn un_buco_spezza_la_curva() {
    let mut night = evening();
    night.hr = vec![
        point(&night, 0, 60.0, 1),
        point(&night, 4, 61.0, 1),
        point(&night, 9, 62.0, 1),
    ];
    let chart = ten_minutes(&night);
    assert_eq!(values(&chart.battito), [vec![60.0, 61.0], vec![62.0]]);
    assert_eq!((chart.battito.basso, chart.battito.alto), (60.0, 62.0));
}

#[test]
fn cambio_di_collegamento_spezza_la_curva() {
    let mut night = evening();
    night.rr = vec![point(&night, 0, 1000.0, 1), point(&night, 1, 990.0, 2)];
    assert_eq!(values(&ten_minutes(&night).rr), [vec![1000.0], vec![990.0]]);
}

#[test]
fn picco_isolato_resta_nella_riduzione() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.ecg = (0..6000)
        .map(|i| Bucket {
            ns: start + i * SECOND / 10,
            min: 0.0,
            max: if i == 1234 { 2.0 } else { 0.5 },
            segment: 1,
        })
        .collect();
    let ecg = chart(
        &night,
        start,
        start + 600 * SECOND,
        100,
        Metric::Rmssd,
        true,
    )
    .ecg;
    assert_eq!(ecg.tratti.len(), 1);
    assert_eq!(ecg.tratti[0].len(), 100);
    assert_eq!(ecg.tratti[0][20][2], 2.0);
    assert_eq!((ecg.basso, ecg.alto), (0.0, 2.0));
}

#[test]
fn nessun_dato_curva_vuota() {
    let night = evening();
    let chart = ten_minutes(&night);
    for curve in [&chart.battito, &chart.rr, &chart.hrv, &chart.ecg] {
        assert!(curve.tratti.is_empty());
    }
}

fn ms(ns: i64) -> i64 {
    ns / 1_000_000
}

#[test]
fn finestra_corta_si_allarga_a_dieci_secondi() {
    let night = evening();
    let t = at("2026-01-15T23:00:00");
    let wide = (t - 3 * SECOND, t + 7 * SECOND);
    assert_eq!(window(&night, ms(t), ms(t + 4 * SECOND)), wide);
    // Gli estremi si ordinano.
    assert_eq!(window(&night, ms(t + 4 * SECOND), ms(t)), wide);
    // Una notte più corta di 10 secondi resta intera.
    let short = self::night(t, t + 6 * SECOND);
    assert_eq!(
        window(&short, ms(t + SECOND), ms(t + 2 * SECOND)),
        (t, t + 6 * SECOND)
    );
}

#[test]
fn finestra_fuori_notte_rientra() {
    let night = evening();
    let (start, end) = bounds(&night);
    let minute = 60 * SECOND;
    assert_eq!(
        window(&night, ms(start - minute), ms(start)),
        (start, start + minute)
    );
    assert_eq!(
        window(&night, ms(end), ms(end + minute)),
        (end - minute, end)
    );
    assert_eq!(window(&night, i64::MIN, i64::MAX), (start, end));
}

#[test]
fn valori_nel_buco_mancano() {
    let mut night = evening();
    night.hr = vec![point(&night, 0, 60.0, 1), point(&night, 20, 70.0, 1)];
    night.rr = vec![point(&night, 0, 1000.0, 1), point(&night, 2, 900.0, 1)];
    night.hrv = vec![hrv_row(&night, 0, true), hrv_row(&night, 2, false)];
    let start = night.summary.start_ns.unwrap();
    let cursor = |second, screened| {
        at_cursor(
            &night,
            ms(start + second * SECOND),
            Metric::Rmssd,
            screened,
            false,
        )
    };

    // Il punto più vicino entro 4 s.
    let near = cursor(3, true);
    assert_eq!(near.ora, "22:15:03");
    assert_eq!((near.battito, near.rr), (Some(60.0), Some(900.0)));
    assert_eq!((near.hrv, near.ecg_mv), (Some(41.0), None));
    assert_eq!(cursor(16, true).battito, Some(70.0));

    let gap = cursor(10, true);
    assert_eq!((gap.battito, gap.rr), (None, None));
    // Tra due finestre, e in una finestra non usabile, l'HRV manca.
    assert_eq!(cursor(400, true).hrv, None);
    assert_eq!(cursor(700, true).hrv, None);
    assert_eq!(cursor(700, false).hrv, Some(50.0));
}

#[test]
fn valori_nell_ora_ripetuta_sono_del_secondo_passaggio() {
    // Il 25 ottobre 2026 a Roma le 02:00-03:00 passano due volte.
    let mut night = night(at("2026-10-25T01:00:00"), at("2026-10-25T05:00:00"));
    // Le prime 02:30 sono 90 minuti dopo l'inizio, le seconde 150.
    let (first, second) = (90 * 60, 150 * 60);
    night.hr = vec![
        point(&night, first, 60.0, 1),
        point(&night, second, 70.0, 1),
    ];
    let start = night.summary.start_ns.unwrap();

    let found = at_cursor(
        &night,
        ms(start + second * SECOND),
        Metric::Rmssd,
        true,
        false,
    );

    assert_eq!((&*found.ora, found.battito), ("02:30:00", Some(70.0)));
}

#[test]
fn fuso_non_valido_usa_lo_scarto_iniziale() {
    let temp = TempDir::new();
    let start = 1_790_000_000 * SECOND; // 21/09/2026 14:13:20 UTC
    let mut session = info();
    session.time_zone = "Nessuno/Posto".into(); // lo scarto è +01:00
    let mut writer = SessionWriter::new(&temp.0, start, "Polar H10 finta", &session).unwrap();
    writer.finish(start + 600 * SECOND, "completed").unwrap();
    let night = Night::load(scan(&temp.0, None).unwrap().remove(0)).unwrap();

    let detail = detail(&night);
    assert_eq!((&*detail.inizio, &*detail.fine), ("15:13:20", "15:23:20"));
    assert_eq!(detail.fuso, "UTC+01:00");
}

#[test]
fn giorno_a_cavallo_del_mese() {
    let day = |start, end| detail(&night(at(start), at(end))).giorno;
    assert_eq!(
        day("2026-01-31T22:15:00", "2026-02-01T05:00:00"),
        "31 gennaio - 1 febbraio 2026"
    );
    assert_eq!(
        day("2026-01-15T22:15:00", "2026-01-16T05:00:00"),
        "15-16 gennaio 2026"
    );
    assert_eq!(
        day("2026-01-15T01:00:00", "2026-01-15T05:00:00"),
        "15 gennaio 2026"
    );
    assert_eq!(
        day("2026-12-31T22:00:00", "2027-01-01T05:00:00"),
        "31 dicembre 2026 - 1 gennaio 2027"
    );
    assert_eq!(detail(&evening()).data, "15/01/2026");
}

fn event(ns: i64, name: &str, detail: &str) -> EventRow {
    EventRow {
        ns,
        name: name.into(),
        detail: detail.into(),
    }
}

fn lost(file: &str, chart: &'static str, hour: u64, kept_ns: Option<i64>) -> Lost {
    Lost {
        file: file.into(),
        chart,
        hour,
        kept_ns,
    }
}

#[test]
fn copia_con_scarto_segna_il_rumore_all_ora_della_riga() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    let (from, to) = (start + 60 * SECOND, start + 480 * SECOND);
    // Il dettaglio resta all'orario dell'originale, due ore prima.
    let original = format!("since_unix_ns={}", from - 7200 * SECOND);
    night.events = vec![
        event(
            from,
            "invalid_data_start",
            &format!("reason=noise; {original}"),
        ),
        event(to, "invalid_data_end", &original),
    ];
    let segni = ten_minutes(&night).segni;
    assert_eq!(segni.len(), 1);
    let segno = &segni[0];
    assert_eq!(
        (segno.tipo, &*segno.testo),
        ("non_valido", "Dati non validi")
    );
    assert_eq!((segno.da_ms, segno.a_ms), (ms(from), Some(ms(to))));
}

#[test]
fn segni_di_interruzioni_e_annotazioni_nell_intervallo() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    let end = night.summary.end_ns.unwrap();
    night.events = vec![
        event(start + 60 * SECOND, "disconnected", "Disconnected"),
        event(start + 90 * SECOND, "connected", "prova"),
        // Finisce scollegata: l'interruzione arriva alla fine della sessione.
        event(start + 500 * SECOND, "disconnected", "Disconnected"),
    ];
    let note = |second, end: Option<i64>, kind: &str, text: &str| Note {
        start_ns: start + second * SECOND,
        end_ns: end.map(|e| start + e * SECOND),
        kind: kind.into(),
        text: text.into(),
        quality: "manual".into(),
        id: 0,
        segment: "1".into(),
        row: String::new(),
    };
    night.annotations = vec![
        note(100, None, "manual", ""),
        note(200, Some(300), "manual", "tosse"),
        note(9000, None, "manual", "fuori"),
    ];
    let segni: Vec<_> = ten_minutes(&night)
        .segni
        .into_iter()
        .map(|s| {
            (
                s.tipo,
                s.da_ms - ms(start),
                s.a_ms.map(|a| a - ms(start)),
                s.testo,
            )
        })
        .collect();
    let row = |tipo, da, a, testo: &str| (tipo, da, a, testo.to_string());
    assert_eq!(
        segni,
        [
            row("interruzione", 60_000, Some(90_000), "Interruzione"),
            row(
                "interruzione",
                500_000,
                Some(ms(end - start)),
                "Interruzione"
            ),
            row("annotazione", 100_000, None, "Nota"),
            row("annotazione", 200_000, Some(300_000), "tosse"),
        ]
    );
}

#[test]
fn interrotta_durata_non_disponibile() {
    let mut night = evening();
    night.summary.state = State::Interrupted;
    night.summary.end_ns = None;
    night.last_ns = Some(at("2026-01-16T02:41:07"));
    let detail = detail(&night);
    assert_eq!(detail.durata, None);
    assert_eq!(detail.stato, "Interrotta");
    assert_eq!(
        (&*detail.titolo, detail.livello),
        ("Sessione interrotta", "warn")
    );
    assert_eq!(
        detail.testo,
        "La registrazione non è stata chiusa. Si consultano i dati scritti fino all'interruzione; il resto non esiste. Lo Shift temporale non è disponibile."
    );
    assert_eq!(
        detail.ultimo_dato.as_deref(),
        Some("Ultimo dato scritto: 02:41:07. Nessuna curva, evento o nota dopo.")
    );
    assert_eq!(detail.fine, "02:41:07");
}

#[test]
fn completata_con_durata_battito_medio_e_fascia() {
    let mut night = evening();
    night.hr = vec![point(&night, 0, 55.0, 1), point(&night, 1, 58.0, 1)];
    let detail = detail(&night);
    assert_eq!(detail.durata.as_deref(), Some("7 h 41 min 20 s"));
    assert_eq!(
        (&*detail.stato, &*detail.titolo),
        ("Completata", "Completata")
    );
    assert_eq!((&*detail.testo, detail.livello), ("", "info"));
    assert_eq!(detail.battito_medio, Some(57));
    assert_eq!(detail.interruzioni, Some(0));
    assert_eq!(detail.in_totale, None);
    assert_eq!(detail.fascia, "Polar H10 finta");
    assert_eq!(detail.fuso, "Europe/Rome");
    assert_eq!(detail.nome, "sintetica");
    assert_eq!(detail.ultimo_dato, None);
}

#[test]
fn senza_battito_la_media_non_e_zero() {
    assert_eq!(detail(&evening()).battito_medio, None);
}

#[test]
fn stop_automatico_dice_perche() {
    let mut night = night(at("2026-01-13T22:15:00"), at("2026-01-14T03:47:12"));
    night.summary.auto_stop_ns = night.summary.end_ns;
    let detail = detail(&night);
    // Non è un riquadro: sta nel campo "Fine" della testata.
    assert_eq!((&*detail.titolo, detail.livello), ("Completata", "info"));
    assert_eq!(
        detail.fine_auto.as_deref(),
        Some("Stop automatico alle 03:47:12 - 15 min di dati non validi")
    );
}

#[test]
fn piu_stati_insieme() {
    let mut night = evening();
    night.summary.state = State::WriteError;
    night.summary.auto_stop_ns = night.summary.end_ns;
    night.summary.interruptions = Interruptions {
        count: 2,
        total_ns: Some(270 * SECOND),
    };
    night.unreadable = vec!["000_ecg.csv".into()];
    night.summary.unreadable = vec!["000_ecg.csv".into(), "001_hr.csv".into()];
    let found = detail(&night);
    assert_eq!(found.stato, "Chiusa per errore di scrittura");
    assert_eq!(
        (&*found.titolo, found.livello),
        ("Chiusa per errore di scrittura", "warn")
    );
    assert_eq!(found.interruzioni, Some(2));
    assert_eq!(found.in_totale.as_deref(), Some("4 min 30 s"));
    let others: Vec<_> = found.altri.iter().map(|a| &*a.titolo).collect();
    assert_eq!(others, ["File illeggibile", "Buchi nei dati"]);
    assert_eq!(
        found.altri[0].testo,
        "I file 000_ecg.csv e 001_hr.csv non si possono leggere. Gli altri dati restano disponibili. Nessun file è stato modificato."
    );
    assert_eq!(
        found.altri[1].testo,
        "2 interruzioni, 4 min 30 s in totale. Le curve restano spezzate: i buchi non si colmano."
    );
}

#[test]
fn file_rr_illeggibile_dice_cosa_manca() {
    let mut night = evening();
    night.unreadable = vec!["001_rr.csv".into()];
    night.lost = vec![lost("001_rr.csv", "hrv", 1, None)];
    let detail = detail(&night);
    assert_eq!(
        (&*detail.titolo, detail.livello),
        ("File illeggibile", "warn")
    );
    assert_eq!(
        detail.testo,
        "Il file 001_rr.csv non si può leggere. Gli altri dati restano disponibili; R-R e HRV di quell'ora sono non disponibili. Nessun file è stato modificato."
    );
}

#[test]
fn eventi_illeggibili_interruzioni_non_disponibili() {
    let mut night = evening();
    night.unreadable = vec!["000_events.csv".into()];
    night.summary.interruptions.total_ns = None;
    let detail = detail(&night);
    assert_eq!((detail.interruzioni, detail.in_totale), (None, None));
}

/// La finestra di 5 minuti numero `index` dall'inizio della notte.
fn hrv_row(night: &Night, index: i64, usable: bool) -> HrvRow {
    let start = night.summary.start_ns.unwrap() + index * 300 * SECOND;
    HrvRow {
        window_start_ns: start,
        window_end_ns: start + 300 * SECOND,
        window_duration_s: Some(300.0),
        complete_window: true,
        rr_count: 280,
        accepted_count: 278,
        coverage_fraction: Some(1.0),
        accepted_fraction: Some(278.0 / 280.0),
        usable_heuristic: usable,
        mean_rr_ms: Some(1068.4),
        hr_from_mean_rr_bpm: Some(56.2),
        sdrr_ms: Some(60.0),
        rmssd_rr_ms: Some(50.0),
        pnn50_rr_pct: Some(25.0),
        successive_pairs: 279,
        sdnn_candidate_ms: usable.then_some(52.0),
        rmssd_candidate_ms: usable.then_some(41.0),
        pnn50_candidate_pct: usable.then_some(19.0),
        candidate_pairs: 270,
        nn_verified: false,
    }
}

#[test]
fn filtrati_non_usabili_con_motivo() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    let mut rows: Vec<HrvRow> = (0..5).map(|i| hrv_row(&night, i, i == 0)).collect();
    rows[2].complete_window = false;
    rows[3].coverage_fraction = Some(0.5);
    rows[4].accepted_count = 200;
    rows[4].accepted_fraction = Some(200.0 / 280.0);
    night.hrv = rows;
    night.events = vec![
        event(start + 310 * SECOND, "disconnected", "Disconnected"),
        event(start + 400 * SECOND, "connected", "prova"),
    ];
    let chart = chart(
        &night,
        start,
        start + 1500 * SECOND,
        600,
        Metric::Rmssd,
        true,
    );

    let why: Vec<&str> = chart.finestre.iter().map(|w| &*w.valori).collect();
    assert_eq!(
        why,
        [
            "Disponibili",
            "Non disponibili: interruzione",
            "Non disponibili: finestra incompleta",
            "Non disponibili: copertura sotto il 90 %",
            "Non disponibili: troppi R-R segnalati",
        ]
    );
    let first = &chart.finestre[0];
    assert_eq!(first.ora, "22:15:00 - 22:20:00");
    assert_eq!(
        (first.sdrr, first.rmssd, first.pnn50),
        (Some(52.0), Some(41.0), Some(19.0))
    );
    assert_eq!(
        (first.copertura.as_deref(), first.segnalati),
        (Some("100 %"), 2)
    );
    let second = &chart.finestre[1];
    assert_eq!(
        (second.sdrr, second.rmssd, second.pnn50),
        (None, None, None)
    );
    assert_eq!(values(&chart.hrv), [vec![41.0]]);
    // I grezzi ci sono in tutte le finestre, ma l'interruzione spezza la curva.
    let raw = polarpap::view::chart(
        &night,
        start,
        start + 1500 * SECOND,
        600,
        Metric::Rmssd,
        false,
    );
    assert_eq!(values(&raw.hrv), [vec![50.0], vec![50.0; 4]]);
    assert_eq!(
        chart.nota_hrv,
        "R-R filtrati (candidati). Battiti NN non verificati. Non per diagnosi."
    );
}

#[test]
fn r_r_medio_dichiarato_grezzo() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.hrv = vec![hrv_row(&night, 0, false), hrv_row(&night, 1, false)];
    let view = |screened| {
        chart(
            &night,
            start,
            start + 600 * SECOND,
            600,
            Metric::MeanRr,
            screened,
        )
    };

    // I file non hanno l'R-R medio filtrato: resta quello grezzo, anche se non usabile.
    let filtered = view(true);
    assert_eq!(filtered.nota_rr_medio, "da R-R grezzi");
    assert_eq!(filtered.finestre[0].rr_medio, Some(1068.0));
    assert_eq!(values(&filtered.hrv), [vec![1068.4, 1068.4]]);

    let raw = view(false);
    let first = &raw.finestre[0];
    assert_eq!(
        (first.sdrr, first.rmssd, first.pnn50),
        (Some(60.0), Some(50.0), Some(25.0))
    );
    assert_eq!(first.valori, "Disponibili");
    assert_eq!(
        raw.nota_hrv,
        "R-R grezzi. Battiti NN non verificati. Non per diagnosi."
    );
}

#[test]
fn eventi_con_nomi_e_dettagli_in_italiano() {
    let mut night = evening();
    let t = |time: &str| at(&format!("2026-01-16T{time}"));
    night.events = vec![
        event(
            night.summary.start_ns.unwrap(),
            "recording_started",
            "firmware=1; NN not verified",
        ),
        event(t("01:05:30"), "disconnected", "Disconnected"),
        event(t("01:08:00"), "connected", "Polar H10 finta; segment=2"),
        event(
            t("02:34:00"),
            "invalid_data_start",
            "reason=noise; since_unix_ns=1",
        ),
        event(t("02:41:00"), "invalid_data_end", "since_unix_ns=2"),
        event(
            t("03:00:00"),
            "invalid_data_start",
            "reason=no_contact; since_unix_ns=3",
        ),
        event(t("03:01:00"), "invalid_data_end", "since_unix_ns=4"),
        event(
            t("03:02:00"),
            "ecg_notifications_missing",
            "No ECG for more than 3 seconds",
        ),
        event(t("03:03:00"), "synthetic_unknown", "x"),
        event(t("03:04:00"), "bluetooth_state", "4"),
        event(
            t("05:00:00"),
            "invalid_data_start",
            "reason=flat; since_unix_ns=5",
        ),
        event(t("05:56:20"), "invalid_data_end", "session_closed"),
        event(
            t("05:56:20"),
            "recording_stopped",
            "ecg_samples=1; rr_intervals=2",
        ),
    ];
    let rows: Vec<_> = detail(&night)
        .eventi
        .into_iter()
        .map(|e| format!("{} | {} | {}", e.ora, e.evento, e.dettaglio))
        .collect();
    assert_eq!(
        rows,
        [
            "22:15:00 | Avvio | Registrazione avviata",
            "01:05:30 | Collegamento perso | Riconnessione automatica avviata",
            "01:08:00 | Ricollegata | Interruzione di 2 min 30 s",
            "02:34:00 | Segnale non valido | Rumore",
            "02:41:00 | Segnale valido | Rumore finito dopo 7 min 0 s",
            "03:00:00 | Segnale non valido | Contatto assente",
            "03:01:00 | Segnale valido | Finito dopo 1 min 0 s",
            "03:02:00 | ECG mancante | Nessun ECG da più di 3 secondi",
            "03:03:00 | Avviso tecnico | ",
            "03:04:00 | Stato del Bluetooth | Spento",
            "05:00:00 | Segnale non valido | Segnale piatto",
            "05:56:20 | Tratto non valido fino alla chiusura | ",
            "05:56:20 | Fine | Fermata a mano, sessione completata",
        ]
    );
}

#[test]
fn fine_per_stop_automatico() {
    let mut night = evening();
    let end = night.summary.end_ns.unwrap();
    night.summary.auto_stop_ns = Some(end);
    night.events = vec![
        event(
            end,
            "auto_stop",
            "15 minutes without valid data; since_unix_ns=1",
        ),
        event(end, "recording_stopped", "ecg_samples=1; rr_intervals=2"),
    ];
    let rows: Vec<_> = detail(&night)
        .eventi
        .into_iter()
        .map(|e| (e.evento, e.dettaglio))
        .collect();
    let row = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        rows,
        [
            row("Stop automatico", "15 minuti continui di dati non validi"),
            row("Fine", "Stop automatico, sessione completata"),
        ]
    );
}

#[test]
fn annotazioni_pronte_per_la_tabella() {
    let mut night = evening();
    night.annotations = vec![
        Note {
            start_ns: at("2026-01-15T22:50:10"),
            end_ns: None,
            kind: "manual".into(),
            text: String::new(),
            quality: "manual".into(),
            id: 1,
            segment: "1".into(),
            row: String::new(),
        },
        Note {
            start_ns: at("2026-01-15T23:40:00"),
            end_ns: Some(at("2026-01-15T23:52:00")),
            kind: "Risveglio".into(),
            text: "Alzato per bere".into(),
            quality: "Automatico".into(),
            id: 2,
            segment: "1".into(),
            row: String::new(),
        },
    ];
    let rows: Vec<_> = detail(&night)
        .annotazioni
        .into_iter()
        .map(|a| (a.inizio, a.fine, a.tipo, a.nota, a.origine))
        .collect();
    let s = String::from;
    assert_eq!(
        rows,
        [
            (s("22:50:10"), None, s("Nota"), None, s("Manuale")),
            (
                s("23:40:00"),
                Some(s("23:52:00")),
                s("Risveglio"),
                Some(s("Alzato per bere")),
                s("Automatico")
            ),
        ]
    );
}

#[test]
fn tacche_alle_ore_tonde() {
    let night = evening();
    let (start, end) = bounds(&night);
    let ticks = |from, to| -> Vec<String> {
        let chart = chart(&night, from, to, 600, Metric::Rmssd, true);
        chart.tacche.into_iter().map(|t| t.testo).collect()
    };
    assert_eq!(
        ticks(start, end),
        ["23:00:00", "00:00:00", "01:00:00", "02:00:00", "03:00:00", "04:00:00", "05:00:00"]
    );
    assert_eq!(
        ticks(start, start + 300 * SECOND),
        ["22:15:00", "22:16:00", "22:17:00", "22:18:00", "22:19:00", "22:20:00"]
    );
    let chart = chart(&night, start, end, 600, Metric::Rmssd, true);
    assert_eq!(chart.tacche[0].ms, ms(at("2026-01-15T23:00:00")));
    assert_eq!((chart.da_ms, chart.a_ms), (ms(start), ms(end)));
}

#[test]
fn orario_assurdo_resta_limitato() {
    let mut night = evening();
    night.summary.state = State::Interrupted;
    night.summary.end_ns = None;
    night.last_ns = Some(at("2226-01-15T22:00:00"));
    night.hr = vec![point(&night, 0, 60.0, 1)];
    let (start, end) = bounds(&night);
    let chart = chart(&night, start, end, usize::MAX, Metric::Rmssd, true);
    assert!(chart.tacche.len() <= 9, "{}", chart.tacche.len());
    assert_eq!(chart.battito.tratti.len(), 1);
    // Un intervallo dentro la notte resta quello chiesto.
    let (from, to) = (at("2026-01-15T23:00:00"), at("2026-01-15T23:30:00"));
    assert_eq!(window(&night, ms(from), ms(to)), (from, to));
}

/// Tipo e fine dei segni di un intervallo ingrandito, in secondi dall'inizio.
fn zoomed(night: &Night, from: i64, to: i64) -> Vec<(&'static str, Option<i64>)> {
    let start = night.summary.start_ns.unwrap();
    let (from, to) = (start + from * SECOND, start + to * SECOND);
    let segni = chart(night, from, to, 600, Metric::Rmssd, true).segni;
    let second = |a| (a - ms(start)) / 1000;
    segni.iter().map(|s| (s.tipo, s.a_ms.map(second))).collect()
}

#[test]
fn tratto_mai_chiuso_resta_anche_ingrandendo_dopo_il_suo_inizio() {
    let mut night = evening();
    night.summary.state = State::Interrupted;
    night.summary.end_ns = None;
    let start = night.summary.start_ns.unwrap();
    night.last_ns = Some(start + 7200 * SECOND);
    night.events = vec![
        event(start + 3000 * SECOND, "invalid_data_start", "reason=noise"),
        event(start + 3000 * SECOND, "disconnected", "Disconnected"),
    ];
    assert_eq!(
        zoomed(&night, 3600, 3900),
        [("interruzione", Some(7200)), ("non_valido", Some(7200))]
    );
}

#[test]
fn con_eventi_persi_un_tratto_mai_chiuso_non_si_allunga() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.summary.interruptions = Interruptions {
        count: 1,
        total_ns: None,
    };
    night.unreadable = vec!["001_events.csv".into()];
    night.events = vec![
        event(start + 100 * SECOND, "invalid_data_start", "reason=noise"),
        event(start + 100 * SECOND, "disconnected", "Disconnected"),
    ];
    night.hrv = (0..3).map(|i| hrv_row(&night, i, true)).collect();

    // Il tratto è solo l'istante in cui è iniziato.
    assert_eq!(
        zoomed(&night, 0, 900),
        [("interruzione", None), ("non_valido", None)]
    );
    assert_eq!(zoomed(&night, 600, 900), []);
    let chart = chart(
        &night,
        start,
        start + 900 * SECOND,
        600,
        Metric::Rmssd,
        true,
    );
    assert_eq!(values(&chart.hrv), [vec![41.0; 3]]);
}

#[test]
fn copertura_arrotondata_per_difetto() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.hrv = [0.897, 0.57, 1.0]
        .into_iter()
        .zip(0..)
        .map(|(coverage, i)| HrvRow {
            coverage_fraction: Some(coverage),
            ..hrv_row(&night, i, false)
        })
        .collect();
    let chart = chart(
        &night,
        start,
        start + 900 * SECOND,
        600,
        Metric::Rmssd,
        true,
    );
    let shown: Vec<_> = chart
        .finestre
        .iter()
        .filter_map(|w| w.copertura.as_deref())
        .collect();
    assert_eq!(shown, ["89 %", "57 %", "100 %"]);
}

#[test]
fn curva_hrv_senza_l_arrotondamento_della_tabella() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.hrv = vec![HrvRow {
        pnn50_candidate_pct: Some(0.4),
        ..hrv_row(&night, 0, true)
    }];
    let chart = chart(
        &night,
        start,
        start + 300 * SECOND,
        600,
        Metric::Pnn50,
        true,
    );
    assert_eq!(values(&chart.hrv), [vec![0.4]]);
    assert_eq!(chart.finestre[0].pnn50, Some(0.0));
}

#[test]
fn con_eventi_persi_i_buchi_non_si_contano() {
    let mut night = evening();
    night.summary.interruptions = Interruptions {
        count: 1,
        total_ns: None,
    };
    night.unreadable = vec!["001_events.csv".into()];
    let detail = detail(&night);
    let gaps = detail.altri.iter().find(|a| a.titolo == "Buchi nei dati");
    assert_eq!(
        gaps.map(|a| &*a.testo),
        Some("Interruzioni non disponibili: eventi illeggibili. Le curve restano spezzate: i buchi non si colmano.")
    );
}

#[test]
fn ora_di_un_file_illeggibile_segnata_sul_suo_grafico() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    let hour = 3600 * SECOND;
    night.lost = vec![
        lost("001_rr.csv", "rr", 1, None),
        lost("001_rr.csv", "hrv", 1, None),
        // Righe tenute fino a metà dell'ora: il segno copre solo il resto.
        lost(
            "002_hr.csv",
            "battito",
            2,
            Some(start + 2 * hour + hour / 2),
        ),
        // L'ultima ora finisce con la notte.
        lost("007_ecg.csv", "ecg", 7, None),
    ];
    let (from, to) = bounds(&night);
    let segni: Vec<_> = chart(&night, from, to, 600, Metric::Rmssd, true)
        .segni
        .into_iter()
        .map(|s| (s.tipo, s.grafico, s.da_ms, s.a_ms, s.testo))
        .collect();
    let row = |chart, from, to, file: &str| {
        let text = format!("Non disponibile: {file}");
        ("non_disponibile", Some(chart), ms(from), Some(ms(to)), text)
    };
    assert_eq!(
        segni,
        [
            row("rr", start + hour, start + 2 * hour, "001_rr.csv"),
            row("hrv", start + hour, start + 2 * hour, "001_rr.csv"),
            row(
                "battito",
                start + 2 * hour + hour / 2,
                start + 3 * hour,
                "002_hr.csv"
            ),
            row("ecg", start + 7 * hour, to, "007_ecg.csv"),
        ]
    );
}

#[test]
fn con_eventi_persi_una_nuova_apertura_non_prolunga_la_precedente() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.unreadable = vec!["001_events.csv".into()];
    let at_second = |second: i64, name: &str| event(start + second * SECOND, name, "reason=noise");
    night.events = vec![
        at_second(3500, "disconnected"),
        at_second(3500, "invalid_data_start"),
        at_second(10_000, "disconnected"),
        at_second(10_000, "invalid_data_start"),
        at_second(10_060, "connected"),
        at_second(10_060, "invalid_data_end"),
    ];
    night.hrv = vec![hrv_row(&night, 20, true)]; // da 6000 a 6300 s

    assert_eq!(
        zoomed(&night, 0, 11_000),
        [
            ("interruzione", None),
            ("interruzione", Some(10_060)),
            ("non_valido", None),
            ("non_valido", Some(10_060)),
        ]
    );
    let chart = chart(
        &night,
        start,
        start + 11_000 * SECOND,
        600,
        Metric::Rmssd,
        true,
    );
    assert_eq!(chart.finestre[0].valori, "Disponibili");
    let closing: Vec<_> = detail(&night).eventi.split_off(4);
    let details: Vec<_> = closing.iter().map(|e| &*e.dettaglio).collect();
    assert_eq!(
        details,
        ["Interruzione di 1 min 0 s", "Rumore finito dopo 1 min 0 s"]
    );
}

#[test]
fn tacche_in_secondi_sotto_i_cinque_minuti() {
    let night = evening();
    let start = night.summary.start_ns.unwrap();
    let ticks = |seconds| {
        let end = start + seconds * SECOND;
        let page = chart(&night, start, end, 600, Metric::Rmssd, true);
        let texts: Vec<String> = page.tacche.into_iter().map(|t| t.testo).collect();
        texts
    };
    let ten = ticks(10);
    assert_eq!(ten.len(), 6);
    assert_eq!(&ten[..2], ["22:15:00", "22:15:02"]);
    assert_eq!(&ticks(30)[..2], ["22:15:00", "22:15:05"]);
    assert_eq!(&ticks(300)[..2], ["22:15:00", "22:16:00"]);
}

#[test]
fn hrv_sotto_i_cinque_minuti_una_linea_per_finestra() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.hrv = vec![
        hrv_row(&night, 0, true),
        hrv_row(&night, 1, true),
        hrv_row(&night, 2, false),
    ];
    let lines = |from: i64, to: i64| {
        let (from, to) = (start + from * SECOND, start + to * SECOND);
        let page = chart(&night, from, to, 600, Metric::Rmssd, true);
        let seconds = |p: &[f64; 3]| ((p[0] as i64 - ms(start)) / 1000, p[1], p[2]);
        let line = |t: &Vec<[f64; 3]>| t.iter().map(seconds).collect::<Vec<_>>();
        page.hrv.tratti.iter().map(line).collect::<Vec<_>>()
    };
    assert_eq!(lines(100, 110), [[(100, 41.0, 41.0), (110, 41.0, 41.0)]]);
    assert_eq!(
        lines(295, 305),
        [
            [(295, 41.0, 41.0), (300, 41.0, 41.0)],
            [(300, 41.0, 41.0), (305, 41.0, 41.0)],
        ]
    );
    assert!(lines(700, 710).is_empty());
}

/// I tratti calcolati da `media_riferimento.py`: `[ms, media]`, o con "colonne"
/// `[ms, minimo, massimo]`.
fn reference<T: serde::de::DeserializeOwned>(input: serde_json::Value) -> Vec<Vec<T>> {
    let mut child = Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/media_riferimento.py"
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.to_string().as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[track_caller]
fn assert_means(curve: &Curva, expected: &[Vec<(f64, f64)>]) {
    let lengths: Vec<usize> = curve.tratti.iter().map(Vec::len).collect();
    let wanted: Vec<usize> = expected.iter().map(Vec::len).collect();
    assert_eq!(lengths, wanted);
    for (got, want) in curve.tratti.iter().flatten().zip(expected.iter().flatten()) {
        assert_eq!((got[0], got[1]), (got[0], got[2]), "punti uniti");
        assert_eq!(got[0], want.0);
        assert!((got[1] - want.1).abs() < 1e-9, "{got:?} {want:?}");
    }
}

/// Venti minuti con buchi, un cambio di collegamento e tratti non validi; a 4000
/// colonne nessun punto si unisce a un altro.
fn broken_night() -> Night {
    let start = at("2026-01-15T22:15:00");
    let mut night = night(start, start + 1200 * SECOND);
    // Circa un punto al secondo, con orari e valori irregolari.
    for i in 0..900_i64 {
        // Un buco di 4 s esatti non spezza, uno di 5 s sì.
        if matches!(i, 101..=103 | 201..=204) {
            continue;
        }
        let ns = start + i * SECOND + (i % 3) * 100_000_000 * i64::from(i > 300);
        let segment = if i < 400 { 1 } else { 2 };
        let value = 50.0 + ((i * 37) % 23) as f64;
        night.hr.push(Point { ns, value, segment });
        let value = 900.0 + ((i * 53) % 211) as f64;
        night.rr.push(Point {
            ns: ns + 250_000_000,
            value,
            segment,
        });
    }
    night.events = vec![
        event(start + 600 * SECOND, "invalid_data_start", "reason=noise"),
        event(start + 660 * SECOND, "invalid_data_end", "reason=noise"),
        // Senza punti dentro: spezza lo stesso.
        event(
            start + 700 * SECOND + 500_000_000,
            "invalid_data_start",
            "reason=noise",
        ),
        event(
            start + 700 * SECOND + 600_000_000,
            "invalid_data_end",
            "reason=noise",
        ),
    ];
    night
}

#[test]
fn media_di_battito_e_rr_come_il_calcolo_indipendente() {
    let night = broken_night();
    let (start, end) = bounds(&night);
    let invalid: Vec<_> = night.events.chunks(2).map(|p| [p[0].ns, p[1].ns]).collect();
    let rows = |points: &[Point]| {
        let row = |p: &Point| serde_json::json!([p.ns, p.value, p.segment]);
        points.iter().map(row).collect::<Vec<_>>()
    };
    let original = chart(&night, start, end, 4000, Metric::Rmssd, true);
    for seconds in [30, 60, 300] {
        let page = average(&night, 4000, Metric::Rmssd, true, seconds, 3);
        // Le curve originali restano quelle di Consultazione.
        for (got, want) in [
            (&page.battito, &original.battito),
            (&page.rr, &original.rr),
            (&page.hrv, &original.hrv),
        ] {
            assert_eq!(got.tratti, want.tratti);
            assert_eq!((got.basso, got.alto), (want.basso, want.alto));
        }
        let media = page.media.unwrap();
        for (curve, points) in [(&media.battito, &night.hr), (&media.rr, &night.rr)] {
            let expected = reference(serde_json::json!({
                "punti": rows(points),
                "non_validi": invalid,
                "meta_ns": i64::from(seconds) * SECOND / 2,
            }));
            assert_eq!(expected.len(), 5);
            assert_means(curve, &expected);
        }
    }
}

#[test]
fn un_tratto_non_valido_mai_chiuso_resta_senza_media() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.summary.state = State::Interrupted;
    night.summary.end_ns = None;
    night.last_ns = Some(start + 2 * SECOND);
    night.hr = (0..3).map(|i| point(&night, i, 60.0, 1)).collect();
    night.events = vec![event(start + SECOND, "invalid_data_start", "reason=noise")];
    let media = average(&night, 600, Metric::Rmssd, true, 60, 3)
        .media
        .unwrap();
    assert_eq!(values(&media.battito), [vec![60.0]]);
    assert_eq!(media.battito.tratti[0][0][0], ms(start) as f64);
}

/// Venti finestre HRV, con un'interruzione e un tratto non valido.
fn hrv_night() -> Night {
    let start = at("2026-01-15T22:15:00");
    // L'ultima delle 20 finestre ha il punto oltre la fine: non si disegna.
    let mut night = night(start, start + 5800 * SECOND);
    let second = |s: i64| start + s * SECOND;
    night.hrv = (0..20)
        .map(|i| {
            let value = (20 + (i * 17) % 31) as f64;
            HrvRow {
                rmssd_candidate_ms: (i != 4).then_some(value),
                mean_rr_ms: Some(1000.0 + value),
                ..hrv_row(&night, i, true)
            }
        })
        .collect();
    // Un'interruzione tra la finestra 7 e l'8, un tratto non valido dentro la 13.
    night.events = vec![
        event(second(2390), "disconnected", "Disconnected"),
        event(second(2410), "connected", "prova"),
        event(second(4000), "invalid_data_start", "reason=noise"),
        event(second(4010), "invalid_data_end", "reason=noise"),
    ];
    night
}

/// La media HRV di `hrv_night` secondo il calcolo indipendente.
fn hrv_reference(night: &Night, screened: bool, windows: usize) -> Vec<Vec<(f64, f64)>> {
    let (start, end) = bounds(night);
    let second = |s: i64| start + s * SECOND;
    let rows: Vec<_> = night
        .hrv
        .iter()
        .map(|w| {
            let value = if screened {
                w.rmssd_candidate_ms
            } else {
                w.mean_rr_ms
            };
            serde_json::json!([w.window_start_ns, w.window_end_ns, value])
        })
        .collect();
    reference(serde_json::json!({
        "finestre": rows,
        "interruzioni": [[second(2390), second(2410)]],
        "non_validi": [[second(4000), second(4010)]],
        "inizio": start,
        "fine": end,
        "lato": windows / 2,
    }))
}

#[test]
fn media_dell_hrv_come_il_calcolo_indipendente() {
    let night = hrv_night();
    let (start, end) = bounds(&night);
    for (metric, screened) in [(Metric::Rmssd, true), (Metric::MeanRr, false)] {
        for windows in [3, 5] {
            let expected = hrv_reference(&night, screened, windows);
            assert_eq!(expected.len(), if screened { 4 } else { 3 });
            let page = average(&night, 4000, metric, screened, 60, windows);
            assert_means(&page.media.unwrap().hrv, &expected);
            let original = chart(&night, start, end, 4000, metric, screened);
            assert_eq!(page.hrv.tratti, original.hrv.tratti);
        }
    }
}

#[test]
fn media_hrv_a_9_finestre_uguale_al_riferimento() {
    let night = hrv_night();
    let (start, end) = bounds(&night);
    let averages = Averages {
        hrv: Some(9),
        ..Default::default()
    };
    let media = draw(&night, start, end, 4000, Metric::Rmssd, true, averages)
        .media
        .unwrap();
    assert_means(&media.hrv, &hrv_reference(&night, true, 9));
    // Le medie spente restano senza curva.
    assert!(media.battito.tratti.is_empty() && media.rr.tratti.is_empty());
}

#[test]
fn media_a_10_e_300_secondi_uguale_al_riferimento() {
    let night = broken_night();
    let (start, end) = bounds(&night);
    let invalid: Vec<_> = night.events.chunks(2).map(|p| [p[0].ns, p[1].ns]).collect();
    for (hr, rr) in [(10, 300), (300, 10)] {
        let averages = Averages {
            hr: Some(hr),
            rr: Some(rr),
            hrv: None,
        };
        let media = draw(&night, start, end, 4000, Metric::Rmssd, true, averages)
            .media
            .unwrap();
        for (curve, points, seconds) in
            [(&media.battito, &night.hr, hr), (&media.rr, &night.rr, rr)]
        {
            let points: Vec<_> = points
                .iter()
                .map(|p| serde_json::json!([p.ns, p.value, p.segment]))
                .collect();
            let expected = reference(serde_json::json!({
                "punti": points,
                "non_validi": invalid,
                "meta_ns": i64::from(seconds) * SECOND / 2,
            }));
            assert_means(curve, &expected);
        }
        assert!(media.hrv.tratti.is_empty());
    }
}

#[test]
fn media_ingrandita_uguale_alla_notte_intera_ai_bordi() {
    let averages = Averages {
        hr: Some(300),
        rr: Some(60),
        hrv: Some(9),
    };
    let media = |night: &Night, from: i64, to: i64| {
        let page = draw(night, from, to, 4000, Metric::Rmssd, true, averages);
        page.media.unwrap()
    };
    let points = |curve: &Curva| -> Vec<(f64, f64)> {
        let points = curve.tratti.iter().flatten();
        points.map(|p| (p[0], p[1])).collect()
    };
    let same = |got: &[(f64, f64)], want: &[(f64, f64)]| {
        assert_eq!(got.len(), want.len(), "{got:?} {want:?}");
        for (got, want) in got.iter().zip(want) {
            assert_eq!(got.0, want.0);
            assert!((got.1 - want.1).abs() < 1e-9, "{got:?} {want:?}");
        }
    };

    let night = broken_night();
    let (start, end) = bounds(&night);
    let whole = media(&night, start, end);
    for (a, b) in [(350, 450), (550, 720), (60, 70)] {
        let (from, to) = (start + a * SECOND, start + b * SECOND);
        let zoomed = media(&night, from, to);
        for (got, all) in [(&zoomed.battito, &whole.battito), (&zoomed.rr, &whole.rr)] {
            let mut want = points(all);
            want.retain(|p| (ms(from) as f64..=ms(to) as f64).contains(&p.0));
            assert!(!want.is_empty());
            same(&points(got), &want);
        }
    }

    let night = hrv_night();
    let (start, end) = bounds(&night);
    let whole = points(&media(&night, start, end).hrv);
    // Cinque minuti o più: gli stessi punti della notte intera.
    let (from, to) = (start + 1000 * SECOND, start + 2000 * SECOND);
    let mut want = whole.clone();
    want.retain(|p| (ms(from) as f64..=ms(to) as f64).contains(&p.0));
    assert_eq!(want.len(), 3);
    same(&points(&media(&night, from, to).hrv), &want);
    // Sotto i cinque minuti: una linea per finestra, al valore della notte intera.
    let (from, to) = (start + 800 * SECOND, start + 1000 * SECOND);
    let value = |middle: i64| {
        let at = ms(start + middle * SECOND) as f64;
        whole.iter().find(|p| p.0 == at).unwrap().1
    };
    let (first, second) = (value(750), value(1050));
    let at = |s: i64| ms(start + s * SECOND) as f64;
    same(
        &points(&media(&night, from, to).hrv),
        &[
            (at(800), first),
            (at(900), first),
            (at(900), second),
            (at(1000), second),
        ],
    );
}

#[test]
fn media_dell_hrv_su_una_notte_piu_corta_di_una_finestra() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.summary.end_ns = Some(start + 200 * SECOND);
    night.last_ns = night.summary.end_ns;
    night.hrv = vec![hrv_row(&night, 0, true)];
    let page = average(&night, 600, Metric::Rmssd, true, 60, 3);
    // La finestra è una linea, e da sola è la sua media.
    assert_eq!(page.media.unwrap().hrv.tratti, page.hrv.tratti);
    assert_eq!(values(&page.hrv), [vec![41.0, 41.0]]);
    night.events = vec![
        event(start + SECOND, "invalid_data_start", "reason=noise"),
        event(start + 2 * SECOND, "invalid_data_end", "reason=noise"),
    ];
    let media = average(&night, 600, Metric::Rmssd, true, 60, 3)
        .media
        .unwrap();
    assert!(media.hrv.tratti.is_empty());
}

#[test]
fn la_media_si_calcola_sui_dati_completi_e_poi_si_riduce() {
    let night = broken_night();
    let (start, end) = bounds(&night);
    let invalid: Vec<_> = night.events.chunks(2).map(|p| [p[0].ns, p[1].ns]).collect();
    let media = average(&night, 100, Metric::Rmssd, true, 30, 3)
        .media
        .unwrap();
    for (curve, points) in [(&media.battito, &night.hr), (&media.rr, &night.rr)] {
        let points: Vec<_> = points
            .iter()
            .map(|p| serde_json::json!([p.ns, p.value, p.segment]))
            .collect();
        let expected: Vec<Vec<[f64; 3]>> = reference(serde_json::json!({
            "punti": points,
            "non_validi": invalid,
            "meta_ns": 15 * SECOND,
            "inizio": start,
            "fine": end,
            "colonne": 100,
        }));
        let lengths: Vec<usize> = curve.tratti.iter().map(Vec::len).collect();
        let wanted: Vec<usize> = expected.iter().map(Vec::len).collect();
        assert_eq!(lengths, wanted);
        for (got, want) in curve.tratti.iter().flatten().zip(expected.iter().flatten()) {
            assert!(
                got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9),
                "{got:?} {want:?}"
            );
        }
    }
}

#[test]
fn con_eventi_persi_un_tratto_non_valido_toglie_solo_l_istante_d_inizio() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    night.unreadable = vec!["001_events.csv".into()];
    night.hr = (0..5)
        .map(|i| point(&night, i, 60.0 + i as f64, 1))
        .collect();
    night.events = vec![event(
        start + 2 * SECOND,
        "invalid_data_start",
        "reason=noise",
    )];
    let media = average(&night, 4000, Metric::Rmssd, true, 60, 3)
        .media
        .unwrap();
    // A 4000 colonne su una notte intera i punti vicini si uniscono: resta il primo.
    assert_eq!(values(&media.battito), [vec![60.5], vec![63.5]]);
}

#[test]
fn ogni_segno_ha_la_sua_famiglia_e_il_rumore_e_uno_solo() {
    let mut night = evening();
    let start = night.summary.start_ns.unwrap();
    let t = |second: i64| start + second * SECOND;
    night.events = vec![
        event(t(10), "disconnected", "Bluetooth turned off"),
        event(t(20), "connected", ""),
        event(t(100), "invalid_data_start", "reason=noise"),
        event(t(160), "invalid_data_end", ""),
        event(t(200), "invalid_data_start", "reason=no_contact"),
        event(t(210), "invalid_data_end", ""),
    ];
    let note = |second, end: i64, kind: &str, quality: &str, text: &str| Note {
        start_ns: t(second),
        end_ns: Some(t(end)),
        kind: kind.into(),
        text: text.into(),
        quality: quality.into(),
        id: 0,
        segment: "1".into(),
        row: String::new(),
    };
    night.annotations = vec![
        note(100, 160, "noise", "automatic", ""),
        note(
            300,
            301,
            "anomaly_hr",
            "confirmed",
            "90 bpm, mediana 60 bpm",
        ),
        note(400, 410, "manual", "manual", "tosse"),
    ];
    night.lost = vec![lost("000_rr.csv", "rr", 0, Some(t(500)))];
    let found: Vec<_> = ten_minutes(&night)
        .segni
        .into_iter()
        .map(|s| (s.famiglia, (s.da_ms - ms(start)) / 1000, s.testo, s.motivo))
        .collect();
    let row = |famiglia, da, testo: &str, motivo: Option<&str>| {
        (famiglia, da, testo.to_string(), motivo.map(String::from))
    };
    assert_eq!(
        found,
        [
            row(
                Famiglia::Assente,
                10,
                "Interruzione",
                Some("Il Bluetooth è stato spento")
            ),
            row(Famiglia::Sospetto, 100, "Rumore", None),
            row(
                Famiglia::Sospetto,
                200,
                "Dati non validi",
                Some("Contatto assente")
            ),
            row(Famiglia::Rilevati, 300, "Anomalia battito", None),
            row(Famiglia::Tuoi, 400, "tosse", None),
            row(Famiglia::Assente, 500, "Non disponibile: 000_rr.csv", None),
        ]
    );
}
