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

#[test]
fn senza_tratto_aperto_non_scade() {
    let mut quality = started();
    run(&mut quality, 1, 870, Some(&noise()));
    run(&mut quality, 871, 910, Some(&regular()));
    assert!(!quality.expired(at(910)));
    run(&mut quality, 911, 915, Some(&noise()));
    assert!(quality.expired(at(915)));
}

/// Pacchetti di `size` campioni all'ora in cui arrivano, con il passo ogni 200 ms.
/// `noisy` riceve l'indice del campione.
fn stream(
    quality: &mut Quality,
    size: usize,
    seconds: usize,
    noisy: impl Fn(usize) -> bool,
) -> Vec<(i64, Change)> {
    let (regular, noise) = (regular(), noise());
    let ms = |ms: i64| T0 + ms * 1_000_000;
    let (mut sent, mut step, mut changes) = (0, 200, Vec::new());
    while sent < seconds * 130 {
        let uv: Vec<i32> = (sent..sent + size)
            .map(|i| {
                if noisy(i) {
                    noise[i % 130]
                } else {
                    regular[i % 130]
                }
            })
            .collect();
        sent += size;
        let now = sent as i64 * 1000 / 130;
        while step < now {
            changes.extend(quality.step(ms(step)).map(|c| (ms(step), c)));
            step += 200;
        }
        changes.extend(quality.samples(ms(now), &uv).map(|c| (ms(now), c)));
    }
    changes
}

#[test]
fn quattro_secondi_di_rumore_non_aprono_un_tratto() {
    for size in [36, 73, 130] {
        // Il disturbo parte in punti diversi del blocco. Limite noto: tra 63 e 67 campioni
        // i due blocchi ai bordi sono entrambi rumorosi, e i blocchi giudicati diventano 5.
        for shift in [0, 30, 62, 68, 100] {
            let mut quality = started();
            let noisy = |i: usize| (10 * 130 + shift..14 * 130 + shift).contains(&(i % (60 * 130)));
            assert_eq!(
                stream(&mut quality, size, 3600, noisy),
                [],
                "pacchetti da {size}, spostamento {shift}"
            );
        }
    }
}

#[test]
fn rumore_continuo_apre_e_ferma_non_prima_di_15_minuti() {
    for size in [36, 73, 130] {
        let mut quality = started();
        let changes = stream(&mut quality, size, 20, |_| true);
        let [(when, Change::Started { reason, since })] = changes[..] else {
            panic!("pacchetti da {size}: {changes:?}");
        };
        assert_eq!(reason, Reason::Noise);
        // Cinque blocchi giudicati, al più tardi un pacchetto dopo.
        assert!(when - at(0) >= 5_000_000_000 && when - at(0) < 6_000_000_000);
        assert!(since >= at(0) && since < at(1));
        assert!(!quality.expired(since + 900_000_000_000 - 1));
        assert!(quality.expired(since + 900_000_000_000));
    }
}

/// "Buono da" si misura come l'azzeramento: dalla fine del tratto non valido.
#[test]
fn un_disturbo_breve_non_riporta_indietro_il_tratto_buono() {
    let mut quality = started();
    run(&mut quality, 1, 10, Some(&noise()));
    run(&mut quality, 11, 40, Some(&regular()));
    assert_eq!(quality.good_for(), Some(30_000_000_000));
    // Due secondi di rumore: nessun tratto, e il conto si ferma al suo inizio.
    assert_eq!(run(&mut quality, 41, 42, Some(&noise())), []);
    assert_eq!(quality.good_for(), Some(30_000_000_000));
    run(&mut quality, 43, 60, Some(&regular()));
    assert_eq!(quality.good_for(), Some(50_000_000_000));
    assert_eq!(quality.counting_since(), Some(at(0)));
    // Al minuto dalla fine del tratto il conteggio si azzera, disturbo compreso.
    run(&mut quality, 61, 70, Some(&regular()));
    assert_eq!(quality.counting_since(), None);
    assert_eq!(quality.good_for(), None);
}
