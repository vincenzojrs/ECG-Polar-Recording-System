use polarpap::quality::{Change, Quality, Reason};

const T0: i64 = 1_790_000_000_000_000_000;

fn at(s: i64) -> i64 {
    T0 + s * 1_000_000_000
}

/// Base alternata 0/10 µV con un picco di 1000 µV ogni 130 campioni.
fn regular() -> Vec<i32> {
    let mut uv: Vec<i32> = (0..130).map(|i| (i % 2) * 10).collect();
    uv[65] = 1000;
    uv
}

fn alternating(a: i32, b: i32) -> Vec<i32> {
    (0..130).map(|i| if i % 2 == 0 { a } else { b }).collect()
}

fn noise() -> Vec<i32> {
    alternating(-300, 300)
}

fn started() -> Quality {
    let mut quality = Quality::default();
    quality.start(at(0));
    quality
}

/// Un secondo per volta: blocco ECG (se c'è), poi il passo, per i secondi `from..=to`.
fn run(quality: &mut Quality, from: i64, to: i64, uv: Option<&[i32]>) -> Vec<(i64, Change)> {
    let mut changes = Vec::new();
    for s in from..=to {
        if let Some(uv) = uv {
            changes.extend(quality.samples(at(s), uv).map(|c| (s, c)));
        }
        changes.extend(quality.step(at(s)).map(|c| (s, c)));
    }
    changes
}

#[test]
fn ecg_regolare_e_valido() {
    let mut quality = started();
    assert_eq!(run(&mut quality, 1, 1200, Some(&regular())), []);
    assert!(!quality.expired(at(1200)));
    assert_eq!(quality.counting_since(), None);
}

#[test]
fn rumore_piatto_contatto_e_dati_mancanti_aprono_un_tratto() {
    let cases = [
        (Some(noise()), None, Reason::Noise),
        (Some(vec![5; 130]), None, Reason::Flat),
        (Some(regular()), Some(false), Reason::NoContact),
        (None, None, Reason::MissingData),
    ];
    for (uv, contact, reason) in cases {
        let mut quality = started();
        assert_eq!(run(&mut quality, 1, 10, Some(&regular())), []);
        quality.contact(contact);
        // Il contatto non passa dai campioni: il passo al secondo 10 lo vede subito.
        assert_eq!(quality.step(at(10)), None);
        assert_eq!(
            run(&mut quality, 11, 20, uv.as_deref()),
            [(
                15,
                Change::Started {
                    reason,
                    since: at(10)
                }
            )],
            "{}",
            reason.as_str()
        );
        assert_eq!(quality.invalid(), Some(reason));
        assert_eq!(quality.counting_since(), Some(at(10)));
    }
}

#[test]
fn soglia_del_rumore() {
    let mut quality = started();
    assert_eq!(run(&mut quality, 1, 20, Some(&alternating(0, 100))), []);
    assert_eq!(
        run(&mut quality, 21, 30, Some(&alternating(0, 101))).len(),
        1
    );
}

#[test]
fn il_tratto_si_chiude_dopo_5_secondi_buoni() {
    let mut quality = started();
    run(&mut quality, 1, 10, Some(&noise()));
    assert_eq!(run(&mut quality, 11, 14, Some(&regular())), []);
    assert_eq!(quality.invalid(), Some(Reason::Noise));
    assert_eq!(
        run(&mut quality, 15, 15, Some(&regular())),
        [(15, Change::Ended { since: at(10) })]
    );
    assert_eq!(quality.invalid(), None);
}

#[test]
fn stop_a_15_minuti_non_prima() {
    let mut quality = started();
    run(&mut quality, 1, 899, Some(&noise()));
    assert!(!quality.expired(at(899)));
    assert!(quality.expired(at(900)));
}

#[test]
fn un_buon_tratto_sotto_il_minuto_non_azzera() {
    let mut quality = started();
    run(&mut quality, 1, 10, Some(&noise()));
    run(&mut quality, 11, 69, Some(&regular()));
    assert_eq!(quality.counting_since(), Some(at(0)));
    run(&mut quality, 70, 80, Some(&noise()));
    assert_eq!(quality.counting_since(), Some(at(0)));

    let mut quality = started();
    run(&mut quality, 1, 10, Some(&noise()));
    run(&mut quality, 11, 70, Some(&regular()));
    assert_eq!(quality.counting_since(), None);
}

#[test]
fn disturbi_isolati_non_contano() {
    let mut quality = started();
    for s in 1..=1200 {
        let uv = if s % 50 == 0 { noise() } else { regular() };
        assert_eq!(run(&mut quality, s, s, Some(&uv)), []);
    }
    assert!(!quality.expired(at(1200)));
}

#[test]
fn il_buco_conta_anche_se_il_pacchetto_arriva_prima_del_passo() {
    let mut quality = started();
    run(&mut quality, 1, 10, Some(&regular()));
    let back = at(10 + 1200);
    assert_eq!(
        quality.samples(back, &regular()[..36]),
        Some(Change::Started {
            reason: Reason::MissingData,
            since: at(10)
        })
    );
    assert_eq!(quality.step(back), None);
    assert!(quality.expired(back));
}

/// Un buco breve seguito da dati buoni non apre un tratto mentre il blocco si riempie.
#[test]
fn un_buco_di_4_secondi_non_apre_un_tratto() {
    let mut quality = started();
    run(&mut quality, 1, 10, Some(&regular()));
    assert_eq!(quality.samples(at(14), &regular()[..36]), None);
    assert_eq!(quality.step(at(15)), None);
    assert_eq!(run(&mut quality, 15, 30, Some(&regular())), []);
}
