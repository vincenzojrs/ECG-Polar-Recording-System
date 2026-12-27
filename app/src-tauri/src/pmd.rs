//! Comandi di misura Polar (PMD), senza Bluetooth.

/// Accetta solo il formato ECG documentato dell'H10: 130 Hz e 14 bit.
pub fn check_settings(data: &[u8]) -> Result<(), String> {
    let (mut rate, mut bits) = (false, false);
    let mut rest = data;
    while !rest.is_empty() {
        let (kind, size) = match (rest.len(), rest[0]) {
            (2.., k @ 0..=2) => (k, 2),
            (2.., k @ (3 | 5)) => (k, 4),
            (2.., k @ 4) => (k, 1),
            _ => return Err("Formato delle impostazioni ECG sconosciuto".into()),
        };
        let len = 2 + usize::from(rest[1]) * size;
        let values = rest
            .get(2..len)
            .ok_or("Impostazioni ECG troncate")?
            .chunks_exact(size);
        for v in values {
            let v = v.iter().rev().fold(0u64, |a, &b| a << 8 | u64::from(b));
            rate |= kind == 0 && v == 130;
            bits |= kind == 1 && v == 14;
        }
        rest = &rest[len..];
    }
    if rate && bits {
        Ok(())
    } else {
        Err("La fascia non offre l'ECG a 130 Hz e 14 bit".into())
    }
}

const SETTINGS: u8 = 1;
const START: u8 = 2;
pub const STOP_ECG: [u8; 2] = [3, 0];

/// Sequenza: richiesta delle impostazioni, controllo, avvio dell'ECG.
#[derive(Default)]
pub struct Pmd {
    pending: Option<u8>,
    data: Vec<u8>,
    started: bool,
}

impl Pmd {
    /// Primo comando, da scrivere sul punto di controllo.
    pub fn begin(&mut self) -> &'static [u8] {
        self.expect(SETTINGS);
        &[SETTINGS, 0]
    }

    pub fn pending(&self) -> Option<u8> {
        self.pending
    }

    pub fn started(&self) -> bool {
        self.started
    }

    /// Restituisce il prossimo comando da scrivere, se c'è.
    pub fn response(&mut self, b: &[u8]) -> Result<Option<&'static [u8]>, String> {
        let &[0xf0, op, 0, error, ref rest @ ..] = b else {
            return Ok(None);
        };
        if self.pending != Some(op) {
            return Ok(None);
        }
        if error != 0 {
            self.pending = None;
            return Err(format!(
                "Comando ECG rifiutato dalla fascia (codice {error}). Chiudi le altre app del sensore e ricollega."
            ));
        }
        if let Some((&more, data)) = rest.split_first() {
            self.data.extend_from_slice(data);
            if more != 0 {
                return Ok(None);
            }
        }
        self.pending = None;
        if op == START {
            self.started = true;
            return Ok(None);
        }
        check_settings(&self.data)?;
        self.expect(START);
        Ok(Some(&[START, 0, 0, 1, 130, 0, 1, 1, 14, 0]))
    }

    fn expect(&mut self, op: u8) {
        self.pending = Some(op);
        self.data.clear();
    }
}
