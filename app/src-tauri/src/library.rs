//! L'elenco corrente e la sessione aperta. Ha un blocco proprio, che non si tiene
//! mai mentre si legge o si calcola, e non conosce la registrazione.

use crate::night::Night;
use crate::sessions::{scan, State, Summary};
use crate::source::Source;
use crate::view::{self, Chart, Detail, Listing, Metric};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Un comando successivo ha preso il posto di questo: non c'è nulla da mostrare.
pub const SUPERSEDED: &str = "Richiesta superata da un comando successivo.";

#[derive(Default)]
pub struct Library(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    last_id: u64,
    /// La cartella dell'ultimo elenco; solo in memoria.
    path: Option<PathBuf>,
    list: Vec<(u64, Summary)>,
    night: Option<Arc<Night>>,
    /// Numeri d'ordine di elenchi e aperture: vale solo l'ultimo comando.
    listing: u64,
    opening: u64,
}

impl Library {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// La cartella dell'ultimo elenco riuscito.
    pub fn folder(&self) -> Option<PathBuf> {
        self.lock().path.clone()
    }

    pub fn list(&self, path: &Path, recording: Option<&Path>) -> Result<Listing, String> {
        let order = {
            let mut inner = self.lock();
            inner.listing += 1;
            inner.listing
        };
        let found = sessions(path, recording)?;
        let mut inner = self.lock();
        if inner.listing != order {
            return Err(SUPERSEDED.into());
        }
        let first = inner.last_id + 1;
        inner.list = (first..).zip(found).collect();
        inner.last_id += inner.list.len() as u64;
        inner.path = Some(path.into());
        Ok(Listing {
            cartella: path.display().to_string(),
            sessioni: inner.list.iter().map(|(id, s)| view::row(*id, s)).collect(),
        })
    }

    /// Apre una sessione dell'ultimo elenco.
    pub fn open(&self, id: u64) -> Result<Detail, String> {
        let (order, summary) = {
            let mut inner = self.lock();
            let entry = inner.list.iter().find(|entry| entry.0 == id);
            let Some(summary) = entry.map(|entry| entry.1.clone()) else {
                return Err("L'elenco è cambiato: scegli di nuovo la sessione.".into());
            };
            inner.opening += 1;
            (inner.opening, summary)
        };
        self.load(order, summary)
    }

    /// Apre la sessione che sta in `path`, senza cambiare l'elenco. Non per una
    /// sessione in registrazione: qui non si sa quale sia.
    pub fn open_path(&self, path: &Path) -> Result<Detail, String> {
        let order = {
            let mut inner = self.lock();
            inner.opening += 1;
            inner.opening
        };
        let mut found = sessions(path, None)?;
        match found.pop() {
            Some(summary) if found.is_empty() => self.load(order, summary),
            _ => Err("Qui non c'è una sola sessione.".into()),
        }
    }

    fn load(&self, order: u64, summary: Summary) -> Result<Detail, String> {
        if summary.state == State::Recording {
            return Err("La sessione è in registrazione: si apre dopo lo stop.".into());
        }
        let night =
            Night::load(summary).map_err(|_| "Questa sessione non si può leggere.".to_string())?;
        let detail = view::detail(&night);
        let mut inner = self.lock();
        if inner.opening != order {
            return Err(SUPERSEDED.into());
        }
        inner.night = Some(Arc::new(night));
        Ok(detail)
    }

    fn night(&self) -> Option<Arc<Night>> {
        self.lock().night.clone()
    }

    /// Senza `da` e `a` si disegna tutta la notte, anche se dura meno di 5 minuti.
    pub fn chart(
        &self,
        da: Option<&str>,
        a: Option<&str>,
        columns: usize,
        hrv: Metric,
        screened: bool,
    ) -> Result<Chart, String> {
        let Some(night) = self.night() else {
            return Err("Nessuna sessione aperta.".into());
        };
        let (from, to) = match (da, a) {
            (Some(da), Some(a)) => view::range(&night, da, a)?,
            _ => view::bounds(&night),
        };
        Ok(view::chart(&night, from, to, columns, hrv, screened))
    }

    /// Chiude la sessione e annulla le aperture ancora in corso.
    pub fn close(&self) {
        let mut inner = self.lock();
        inner.opening += 1;
        inner.night = None;
    }

    /// La cartella della sessione aperta.
    pub fn reveal_path(&self) -> Option<PathBuf> {
        let Source::Folder(path) = self.night()?.summary.source.clone();
        Some(path)
    }
}

fn sessions(path: &Path, recording: Option<&Path>) -> Result<Vec<Summary>, String> {
    scan(path, recording).map_err(|_| "Non riesco a leggere la cartella.".into())
}
