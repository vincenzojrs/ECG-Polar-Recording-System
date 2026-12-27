//! Giudizio del segnale: quando quello che arriva non è un ECG, senza file né Bluetooth.
//! `now` è in nanosecondi Unix, come nel motore di registrazione.

const SECOND: i64 = 1_000_000_000;
/// Un secondo di ECG a 130 Hz.
const BLOCK: usize = 130;
/// Mediana dei salti tra campioni vicini, in µV. Valore di partenza, da provare con la fascia.
const NOISE_UV: u32 = 100;
const MISSING_AFTER: i64 = 3 * SECOND;
/// Durata che apre o chiude un tratto.
const HOLD: i64 = 5 * SECOND;
/// Dati buoni che azzerano il conteggio verso lo stop.
const RESET_AFTER: i64 = 60 * SECOND;
const STOP_AFTER: i64 = 15 * 60 * SECOND;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    NoContact,
    MissingData,
    Flat,
    Noise,
}

impl Reason {
    /// Il testo scritto negli eventi della sessione.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoContact => "no_contact",
            Self::MissingData => "missing_data",
            Self::Flat => "flat",
            Self::Noise => "noise",
        }
    }
}

/// Inizio o fine di un tratto non valido; `since` è l'inizio reale.
#[derive(Debug, PartialEq)]
pub enum Change {
    Started { reason: Reason, since: i64 },
    Ended { since: i64 },
}

#[derive(Default)]
pub struct Quality {
    buffer: Vec<i32>,
    /// Ultimo blocco giudicato; `None` finché non ce n'è uno dopo un'interruzione.
    block: Option<Option<Reason>>,
    contact: Option<bool>,
    last_ecg: Option<i64>,
    bad_since: Option<i64>,
    good_since: Option<i64>,
    open: Option<Reason>,
    ended: Option<i64>,
    counting: Option<i64>,
}

impl Quality {
    pub fn start(&mut self, now: i64) {
        *self = Self {
            last_ecg: Some(now),
            ..Self::default()
        };
    }

    pub fn samples(&mut self, now: i64, uv: &[i32]) -> Option<Change> {
        // Il buco si giudica prima di aggiornare l'ora: dopo uno stop del computer
        // il pacchetto può arrivare prima del passo.
        let mut change = None;
        if self.missing(now) {
            change = self.step(now);
            self.buffer.clear();
            self.block = None;
        }
        self.last_ecg = Some(now);
        self.buffer.extend_from_slice(uv);
        while self.buffer.len() >= BLOCK {
            let verdict = judge_block(&self.buffer[..BLOCK]);
            self.buffer.drain(..BLOCK);
            self.block = Some(verdict);
            let next = match self.contact {
                Some(false) => self.judge(now, Some(Reason::NoContact), now),
                _ => self.judge(now, verdict, now - SECOND),
            };
            change = change.or(next);
        }
        change
    }

    pub fn contact(&mut self, contact: Option<bool>) {
        self.contact = contact;
    }

    /// Collegamento rifatto: il blocco a metà non vale più, il conteggio sì.
    pub fn link_reset(&mut self) {
        self.buffer.clear();
        self.block = None;
        self.contact = None;
    }

    pub fn step(&mut self, now: i64) -> Option<Change> {
        if self.contact == Some(false) {
            self.judge(now, Some(Reason::NoContact), now)
        } else if self.missing(now) {
            self.judge(now, Some(Reason::MissingData), self.last_ecg?)
        } else {
            self.judge(now, self.block?, now)
        }
    }

    /// Motivo del tratto aperto.
    pub fn invalid(&self) -> Option<Reason> {
        self.open
    }

    pub fn counting_since(&self) -> Option<i64> {
        self.counting
    }

    pub fn expired(&self, now: i64) -> bool {
        self.open.is_some() && self.counting.is_some_and(|t| now - t >= STOP_AFTER)
    }

    fn missing(&self, now: i64) -> bool {
        self.last_ecg.is_some_and(|t| now - t > MISSING_AFTER)
    }

    /// `onset` è da quando vale il giudizio, se è appena cambiato.
    fn judge(&mut self, now: i64, verdict: Option<Reason>, onset: i64) -> Option<Change> {
        if verdict.is_some() {
            self.good_since = None;
            self.bad_since.get_or_insert(onset);
        } else {
            self.bad_since = None;
            self.good_since.get_or_insert(onset);
        }
        // Un disturbo iniziato entro il minuto tiene il conteggio finché non si sa se è un tratto.
        let seen = self.bad_since.or(self.last_ecg);
        if self.open.is_none()
            && self
                .ended
                .zip(seen)
                .is_some_and(|(end, t)| t - end >= RESET_AFTER)
        {
            (self.ended, self.counting) = (None, None);
        }
        match (self.open, verdict) {
            (None, Some(reason)) => {
                let since = self.bad_since.filter(|&t| now - t >= HOLD)?;
                self.open = Some(reason);
                self.counting.get_or_insert(since);
                Some(Change::Started { reason, since })
            }
            (Some(_), None) => {
                let since = self.good_since.filter(|&t| now - t >= HOLD)?;
                self.open = None;
                self.ended = Some(since);
                Some(Change::Ended { since })
            }
            _ => None,
        }
    }
}

fn judge_block(uv: &[i32]) -> Option<Reason> {
    if uv.iter().all(|&v| v == uv[0]) {
        return Some(Reason::Flat);
    }
    let mut steps: Vec<u32> = uv.windows(2).map(|w| w[0].abs_diff(w[1])).collect();
    let middle = steps.len() / 2;
    let (_, &mut median, _) = steps.select_nth_unstable(middle);
    (median > NOISE_UV).then_some(Reason::Noise)
}
