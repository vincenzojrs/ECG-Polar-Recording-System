//! L'elenco corrente e la sessione aperta. Ha un blocco proprio, che non si tiene
//! mai mentre si legge o si calcola, e non conosce la registrazione.

use crate::night::{note_id, Night, Note};
use crate::session::{annotation_row, write_annotations};
use crate::sessions::{is_zip, scan, State, Summary};
use crate::source::Source;
use crate::view::{self, Annotazione, Chart, Detail, Listing, Metric};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Un comando successivo ha preso il posto di questo: non c'è nulla da mostrare.
pub const SUPERSEDED: &str = "Richiesta superata da un comando successivo.";

const NOT_SAVED: &str = "Non riesco a scrivere annotations.csv. La nota resta nel modulo: controlla spazio e permessi, poi riprova. I campioni non sono stati toccati.";
const NOT_REMOVED: &str = "Non riesco a scrivere annotations.csv: l'annotazione non è stata rimossa. Controlla spazio e permessi, poi riprova.";
const READ_ONLY: &str = "Questa annotazione non si può modificare.";

#[derive(Default)]
pub struct Library(
    Mutex<Inner>,
    /* le annotazioni si scrivono una alla volta */ Mutex<()>,
);

#[derive(Default)]
struct Inner {
    last_id: u64,
    /// La cartella scelta dall'utente; solo in memoria.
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

    /// La cartella scelta dall'utente; solo in memoria.
    pub fn folder(&self) -> Option<PathBuf> {
        self.lock().path.clone()
    }

    pub fn remember(&self, path: &Path) {
        self.lock().path = Some(path.into());
    }

    fn next_listing(&self) -> u64 {
        let mut inner = self.lock();
        inner.listing += 1;
        inner.listing
    }

    /// Come `list`, chiedendo di nuovo dopo la lettura quale sessione si sta registrando:
    /// se è cambiata, per esempio per un avvio nel frattempo, rifà l'elenco una volta.
    pub fn list_live(
        &self,
        path: &Path,
        mut recording: impl FnMut() -> Option<PathBuf>,
    ) -> Result<Listing, String> {
        let order = self.next_listing();
        let before = recording();
        let listing = self.list_at(order, path, before.as_deref())?;
        let after = recording();
        if after == before {
            return Ok(listing);
        }
        self.list_at(order, path, after.as_deref())
    }

    pub fn list(&self, path: &Path, recording: Option<&Path>) -> Result<Listing, String> {
        self.list_at(self.next_listing(), path, recording)
    }

    fn list_at(
        &self,
        order: u64,
        path: &Path,
        recording: Option<&Path>,
    ) -> Result<Listing, String> {
        if self.lock().listing != order {
            return Err(SUPERSEDED.into());
        }
        let found = sessions(path, recording);
        // Gli identificativi si riservano col blocco; le righe si preparano senza.
        let first = {
            let mut inner = self.lock();
            if inner.listing != order {
                return Err(SUPERSEDED.into());
            }
            let first = inner.last_id + 1;
            inner.last_id += found.as_ref().map_or(0, |f| f.len() as u64);
            first
        };
        let list: Vec<(u64, Summary)> = (first..).zip(found?).collect();
        let rows = list.iter().map(|(id, s)| view::row(*id, s)).collect();
        let mut inner = self.lock();
        if inner.listing != order {
            return Err(SUPERSEDED.into());
        }
        inner.list = list;
        Ok(Listing {
            cartella: path.display().to_string(),
            sessioni: rows,
        })
    }

    /// Apre una sessione dell'ultimo elenco.
    pub fn open(&self, id: u64) -> Result<Detail, String> {
        let (order, summary) = {
            let mut inner = self.lock();
            // Anche un'apertura rifiutata supera quelle in corso.
            inner.opening += 1;
            let entry = inner.list.iter().find(|entry| entry.0 == id);
            let Some(summary) = entry.map(|entry| entry.1.clone()) else {
                return Err("L'elenco è cambiato: scegli di nuovo la sessione.".into());
            };
            (inner.opening, summary)
        };
        self.load(order, Ok(summary))
    }

    /// Apre la sessione che sta in `path`, senza cambiare l'elenco. Non per una
    /// sessione in registrazione: qui non si sa quale sia.
    pub fn open_path(&self, path: &Path) -> Result<Detail, String> {
        let order = {
            let mut inner = self.lock();
            inner.opening += 1;
            inner.opening
        };
        let summary = sessions(path, None).and_then(|mut found| match found.pop() {
            Some(summary) if found.is_empty() => Ok(summary),
            _ => Err("Qui non c'è una sola sessione.".into()),
        });
        self.load(order, summary)
    }

    /// Carica senza blocco. Se intanto è arrivato un altro comando, non conta
    /// più nemmeno l'errore.
    fn load(&self, order: u64, summary: Result<Summary, String>) -> Result<Detail, String> {
        let read = summary.and_then(|summary| {
            if summary.state == State::Recording {
                return Err("La sessione è in registrazione: si apre dopo lo stop.".into());
            }
            let night = Night::load(summary)
                .map_err(|_| "Questa sessione non si può leggere.".to_string())?;
            Ok((view::detail(&night), night))
        });
        let mut inner = self.lock();
        if inner.opening != order {
            return Err(SUPERSEDED.into());
        }
        let (detail, night) = read?;
        inner.night = Some(Arc::new(night));
        Ok(detail)
    }

    fn night(&self) -> Option<Arc<Night>> {
        self.lock().night.clone()
    }

    /// Senza `da` e `a` si disegna tutta la notte, anche se dura meno di 10 secondi.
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
            (None, None) => view::bounds(&night),
            // Un estremo solo è un'ora non scritta.
            _ => view::range(&night, da.unwrap_or_default(), a.unwrap_or_default())?,
        };
        let mut chart = view::chart(&night, from, to, columns, hrv, screened);
        if to - from <= view::ORIGINAL_ECG_NS {
            let samples = night.ecg_samples(from, to).map_err(|_| {
                "Non riesco a leggere i campioni originali di questo intervallo.".to_string()
            })?;
            view::original_ecg(&mut chart, from, to, &samples);
        }
        Ok(chart)
    }

    /// Le medie mobili di tutta la notte, nelle sole ampiezze che la pagina offre.
    pub fn average(
        &self,
        columns: usize,
        hrv: Metric,
        screened: bool,
        seconds: u32,
        windows: usize,
    ) -> Result<Chart, String> {
        if !matches!(seconds, 30 | 60 | 300) || !matches!(windows, 3 | 5) {
            return Err("Ampiezza non valida.".into());
        }
        let Some(night) = self.night() else {
            return Err("Nessuna sessione aperta.".into());
        };
        Ok(view::average(
            &night, columns, hrv, screened, seconds, windows,
        ))
    }

    /// Crea (`id` è `None`) o modifica un'annotazione della sessione `chiave`.
    /// Torna l'elenco aggiornato.
    pub fn save_annotation(
        &self,
        chiave: &str,
        id: Option<u64>,
        inizio: &str,
        fine: &str,
        tipo: &str,
        nota: &str,
    ) -> Result<Vec<Annotazione>, String> {
        if !matches!(tipo, "awakening" | "movement" | "manual") {
            return Err("Tipo di annotazione non valido.".into());
        }
        self.annotate(chiave, NOT_SAVED, |night, notes| {
            let at = id.map(|id| position(notes, id)).transpose()?;
            let old = at.map(|at| &notes[at]);
            if old.is_some_and(|n| n.quality != "manual") {
                return Err(READ_ONLY.into());
            }
            let (start_ns, end_ns) = view::note_times(night, old, inizio, fine)?;
            let segment = match old {
                Some(old) if old.start_ns == start_ns => old.segment.clone(),
                _ => view::segment_at(night, start_ns),
            };
            let note = Note {
                id: id.unwrap_or_else(note_id),
                start_ns,
                end_ns,
                kind: tipo.into(),
                text: nota.into(),
                quality: "manual".into(),
                segment,
                row: String::new(),
            };
            match at {
                Some(at) => notes[at] = note,
                None => notes.push(note),
            }
            notes.sort_by_key(|n| n.start_ns);
            Ok(())
        })
    }

    pub fn remove_annotation(&self, chiave: &str, id: u64) -> Result<Vec<Annotazione>, String> {
        self.annotate(chiave, NOT_REMOVED, |_, notes| {
            let at = position(notes, id)?;
            if notes[at].quality != "manual" {
                return Err(READ_ONLY.into());
            }
            notes.remove(at);
            Ok(())
        })
    }

    /// Cambia le annotazioni su disco e poi in memoria, senza il blocco della libreria
    /// mentre si legge e si scrive.
    fn annotate(
        &self,
        chiave: &str,
        failed: &str,
        change: impl FnOnce(&Night, &mut Vec<Note>) -> Result<(), String>,
    ) -> Result<Vec<Annotazione>, String> {
        let _one_at_a_time = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let Some(night) = self.night().filter(|n| view::key(&n.summary) == chiave) else {
            return Err("La sessione aperta è cambiata: nessuna modifica.".into());
        };
        if let Some(reason) = view::not_annotatable(&night) {
            return Err(reason.into());
        }
        let Source::Folder(folder) = &night.summary.source else {
            return Err(failed.into());
        };
        // Mai sopra a ciò che qualcun altro ha scritto nel frattempo.
        let on_disk = match std::fs::read(folder.join("annotations.csv")) {
            Ok(content) => Some(content),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(failed.into()),
        };
        if on_disk != night.annotations_file {
            return Err("annotations.csv è cambiato sul disco dopo l'apertura: non lo sovrascrivo. Riapri la sessione in Consultazione.".into());
        }
        let mut notes = night.annotations.clone();
        change(&night, &mut notes)?;
        // Le righe non toccate tornano com'erano.
        let rows = notes.iter().map(|n| match n.row.as_str() {
            "" => annotation_row(
                n.start_ns, &n.kind, n.end_ns, &n.text, &n.quality, &n.segment,
            ),
            row => row.into(),
        });
        let content = write_annotations(folder, rows).map_err(|_| failed.to_string())?;
        let mut next = Night::clone(&night);
        next.annotations = notes;
        next.annotations_file = Some(content);
        let list = view::notes(&next);
        let mut inner = self.lock();
        // Se intanto la sessione è stata chiusa o cambiata, in memoria non c'è altro da fare.
        if inner.night.as_ref().is_some_and(|n| Arc::ptr_eq(n, &night)) {
            inner.night = Some(Arc::new(next));
        }
        Ok(list)
    }

    /// Chiude la sessione e annulla le aperture ancora in corso.
    pub fn close(&self) {
        let mut inner = self.lock();
        inner.opening += 1;
        inner.night = None;
    }

    /// La sessione aperta, per l'area Shift.
    pub fn opened(&self) -> Option<Summary> {
        self.night().map(|night| night.summary.clone())
    }

    /// La cartella o l'archivio ZIP della sessione aperta.
    pub fn reveal_path(&self) -> Option<PathBuf> {
        match &self.night()?.summary.source {
            Source::Folder(path) => Some(path.clone()),
            Source::Zip { archive, .. } => Some(archive.clone()),
        }
    }
}

fn position(notes: &[Note], id: u64) -> Result<usize, String> {
    let found = notes.iter().position(|n| n.id == id);
    found.ok_or_else(|| "Questa annotazione non c'è più.".into())
}

fn sessions(path: &Path, recording: Option<&Path>) -> Result<Vec<Summary>, String> {
    scan(path, recording).map_err(|err| {
        if is_zip(path) {
            if err.kind() == std::io::ErrorKind::InvalidData {
                err.to_string()
            } else {
                "Non riesco a leggere l'archivio ZIP.".into()
            }
        } else {
            "Non riesco a leggere la cartella.".into()
        }
    })
}
