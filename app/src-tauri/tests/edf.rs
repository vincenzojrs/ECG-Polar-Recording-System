//! Scrittura EDF+ da campioni e annotazioni sintetici, riletta con un lettore minimo.

use jiff::tz::TimeZone;
use polarpap::edf::encode;
use polarpap::night::{Note, Point};

const SECOND: i64 = 1_000_000_000;
/// 15/01/2026 21:15:00 UTC, le 22:15:00 a Roma.
const START: i64 = 1_768_511_700 * SECOND;

fn rome() -> TimeZone {
    TimeZone::get("Europe/Rome").unwrap()
}

/// `count` campioni a `hz` da `start`, con valori in mV riconoscibili.
fn samples(start: i64, count: usize, hz: f64, segment: u32) -> Vec<Point> {
    (0..count)
        .map(|i| Point {
            ns: start + (i as f64 * 1e9 / hz).round() as i64,
            value: (i % 100) as f64 / 1000.0 - 0.05,
            segment,
        })
        .collect()
}

struct Edf {
    header: String,
    date: String,
    time: String,
    duration: String,
    ecg: Vec<i16>,
    /// Il primo TAL di ogni record: l'inizio del record.
    records: Vec<String>,
    /// Inizio, durata e testo.
    notes: Vec<(String, String, String)>,
}

fn read(bytes: &[u8]) -> Edf {
    let text = |from: usize, len: usize| {
        let field = std::str::from_utf8(&bytes[from..from + len]).unwrap();
        field.trim_end().to_string()
    };
    let size: usize = text(184, 8).parse().unwrap();
    let records: usize = text(236, 8).parse().unwrap();
    assert_eq!((size, text(252, 4).as_str()), (768, "2"));
    let per = |signal: usize| -> usize { text(256 + 2 * 216 + signal * 8, 8).parse().unwrap() };
    let (ecg_len, note_len) = (per(0) * 2, per(1) * 2);
    assert_eq!(bytes.len(), size + records * (ecg_len + note_len));
    let mut edf = Edf {
        header: text(0, 256),
        date: text(168, 8),
        time: text(176, 8),
        duration: text(244, 8),
        ecg: Vec::new(),
        records: Vec::new(),
        notes: Vec::new(),
    };
    for record in bytes[size..].chunks(ecg_len + note_len) {
        let values = record[..ecg_len].chunks(2);
        edf.ecg
            .extend(values.map(|v| i16::from_le_bytes([v[0], v[1]])));
        let tals = record[ecg_len..].split(|&b| b == 0);
        for (i, tal) in tals.filter(|t| !t.is_empty()).enumerate() {
            let tal = std::str::from_utf8(tal).unwrap();
            let mut parts = tal.strip_suffix('\x14').unwrap().split('\x14');
            let (onset, duration) = match parts.next().unwrap().split_once('\x15') {
                Some((onset, duration)) => (onset, duration),
                None => (tal.split('\x14').next().unwrap(), ""),
            };
            let label = parts.next().unwrap_or_default();
            if i == 0 {
                assert_eq!(label, "");
                edf.records.push(onset.into());
            } else {
                edf.notes
                    .push((onset.into(), duration.into(), label.into()));
            }
        }
    }
    edf
}

fn one(samples: &[Point], notes: &[Note]) -> Edf {
    let files = encode(samples, notes, &rome()).unwrap();
    assert_eq!(files.len(), 1);
    read(&files[0])
}

#[test]
fn intestazione_e_campioni() {
    let edf = one(&samples(START + SECOND / 4, 260, 130.0, 1), &[]);
    assert!(edf.header.starts_with("0       X X X X "));
    assert!(edf.header.contains("Startdate 15-JAN-2026 X X PolarPAP "));
    assert!(edf.header.contains("EDF+C"));
    assert_eq!(
        (edf.date.as_str(), edf.time.as_str()),
        ("15.01.26", "22.15.00")
    );
    assert_eq!(edf.duration, "1");
    assert_eq!(edf.records, ["+0.25", "+1.25"]);
    assert_eq!(edf.ecg.len(), 260);
    assert_eq!(edf.ecg[..3], [-50, -49, -48]);
    assert_eq!(edf.ecg[99], 49);
    assert!(edf.notes.is_empty());
}

#[test]
fn limiti_a_16_bit() {
    let mut data = samples(START, 130, 130.0, 1);
    (data[0].value, data[1].value) = (-32.768, 32.767);
    assert_eq!(one(&data, &[]).ecg[..2], [i16::MIN, i16::MAX]);
    for bad in [32.768, -32.769, 0.0005] {
        data[1].value = bad;
        assert!(encode(&data, &[], &rome()).is_err(), "{bad}");
    }
    assert!(encode(&[], &[], &rome()).is_err());
}

#[test]
fn durata_del_record_dalla_frequenza_misurata() {
    // 8 ore a 130,02 Hz: la linea del tempo del file deriva meno di 0,1 s.
    let data = samples(START, 8 * 3600 * 130, 130.02, 1);
    let edf = one(&data, &[]);
    assert_eq!(edf.duration, "0.999846");
    let last = edf.records.len() - 1;
    let onset: f64 = edf.records[last].parse().unwrap();
    let real = (data[last * 130].ns - START) as f64 / 1e9;
    assert!((onset - real).abs() < 0.1, "{onset} {real}");
    // Sotto i 1300 campioni non si misura.
    assert_eq!(one(&samples(START, 1299, 125.0, 1), &[]).duration, "1");
    assert_eq!(one(&samples(START, 1300, 125.0, 1), &[]).duration, "1.04");
}

#[test]
fn ultimo_record_completato_e_segnato() {
    let edf = one(&samples(START, 200, 130.0, 1), &[]);
    assert_eq!(edf.ecg.len(), 260);
    assert_eq!(edf.ecg[199], 49);
    assert!(edf.ecg[200..].iter().all(|&v| v == 0));
    assert_eq!(
        edf.notes,
        [(
            "+1.538461538".into(),
            "0.461538462".into(),
            "Riempimento".into()
        )]
    );
}

#[test]
fn un_file_per_ogni_tratto_continuo() {
    // Cambio di collegamento senza salto, salto di oltre 100 ms, orario che non cresce.
    let mut data = samples(START, 130, 130.0, 1);
    data.extend(samples(START + SECOND, 130, 130.0, 2));
    data.extend(samples(START + 3 * SECOND, 130, 130.0, 2));
    data.extend(samples(START + 3 * SECOND, 130, 130.0, 2));
    // Fino a 100 ms dopo l'ultimo campione il tratto continua.
    let next = data.last().unwrap().ns + 100_000_000;
    data.extend(samples(next, 130, 130.0, 2));
    let files = encode(&data, &[], &rome()).unwrap();
    let files: Vec<Edf> = files.iter().map(|f| read(f)).collect();
    let found: Vec<(usize, &str)> = files
        .iter()
        .map(|f| (f.ecg.len(), f.time.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (130, "22.15.00"),
            (130, "22.15.01"),
            (130, "22.15.03"),
            (260, "22.15.03")
        ]
    );
}

/// Un'annotazione a `from` secondi da `START`, con la fine eventuale.
fn note(from: f64, to: Option<f64>, kind: &str, text: &str) -> Note {
    let at = |s: f64| START + (s * 1e9) as i64;
    Note {
        id: 0,
        start_ns: at(from),
        end_ns: to.map(at),
        kind: kind.into(),
        text: text.into(),
        quality: "manual".into(),
        segment: "1".into(),
        row: String::new(),
    }
}

fn labels(edf: &Edf) -> Vec<(&str, &str, &str)> {
    let notes = edf.notes.iter();
    notes
        .map(|n| (n.0.as_str(), n.1.as_str(), n.2.as_str()))
        .collect()
}

#[test]
fn annotazioni_con_orario_vero_e_testo() {
    let data = samples(START + SECOND / 2, 260, 130.0, 1);
    let notes = [
        note(-2.0, None, "awakening", ""),
        note(0.75, Some(1.5), "movement", "girato\x14a \nsinistra\0"),
        note(1.0, None, "manual", "\t"),
        note(1.25, None, "noise", ""),
        note(3600.0, None, "anomaly_hr", "72 bpm, mediana 60 bpm"),
    ];
    let edf = one(&data, &notes);
    // Più annotazioni che record: nessuna si perde.
    assert_eq!(edf.records.len(), 2);
    assert_eq!(
        labels(&edf),
        [
            ("-2", "", "Risveglio"),
            ("+0.75", "0.75", "giratoa sinistra"),
            ("+1", "", "Nota"),
            ("+1.25", "", "Rumore"),
            ("+3600", "", "72 bpm, mediana 60 bpm"),
        ]
    );
}

#[test]
fn annotazioni_nei_tratti() {
    // Tratti a 0-1 s, 10-11 s e 20-21 s.
    let mut data = samples(START, 130, 130.0, 1);
    data.extend(samples(START + 10 * SECOND, 130, 130.0, 2));
    data.extend(samples(START + 20 * SECOND, 130, 130.0, 3));
    let notes = [
        note(-1.0, None, "manual", "prima"),
        note(0.5, Some(25.0), "manual", "lunga"),
        note(5.0, None, "manual", "nel buco"),
        note(10.0, Some(20.0), "manual", "finisce al terzo"),
        note(20.5, None, "manual", "ultima"),
    ];
    let files = encode(&data, &notes, &rome()).unwrap();
    let files: Vec<Edf> = files.iter().map(|f| read(f)).collect();
    assert_eq!(files.len(), 3);
    assert_eq!(
        labels(&files[0]),
        [
            ("-1", "", "prima"),
            ("+0.5", "24.5", "lunga"),
            ("+5", "", "nel buco")
        ]
    );
    // La fine è esclusa: un intervallo che finisce dove inizia un tratto non ci arriva.
    assert_eq!(
        labels(&files[1]),
        [("+0", "15", "lunga"), ("+0", "10", "finisce al terzo")]
    );
    assert_eq!(
        labels(&files[2]),
        [("+0", "5", "lunga"), ("+0.5", "", "ultima")]
    );
}

#[test]
fn cambio_dell_ora_legale() {
    // 29/03/2026 01:59:59 a Roma: un secondo dopo sono le 03:00:00.
    let start = 1_774_745_999 * SECOND;
    let data = samples(start, 260, 130.0, 1);
    let mut after = note(0.0, None, "manual", "dopo il cambio");
    after.start_ns = start + SECOND + SECOND / 2;
    let edf = one(&data, &[after]);
    assert_eq!(
        (edf.date.as_str(), edf.time.as_str()),
        ("29.03.26", "01.59.59")
    );
    // I secondi restano quelli trascorsi, non quelli dell'orologio.
    assert_eq!(labels(&edf), [("+1.5", "", "dopo il cambio")]);
}

#[test]
fn anche_il_tipo_perde_i_caratteri_di_controllo() {
    let data = samples(START, 130, 130.0, 1);
    let edf = one(&data, &[note(0.5, None, "altro\x14tipo\0", "\0")]);
    assert_eq!(labels(&edf), [("+0.5", "", "altrotipo")]);
}
