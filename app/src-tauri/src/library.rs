//! L'elenco corrente e la sessione aperta. Ha un blocco proprio, che non si tiene
//! mai mentre si legge o si calcola, e non conosce la registrazione.

use crate::anomalies::{find, Proposal, Signal};
use crate::extract;
use crate::log::{self, Registro};
use crate::night::{note_id, Night, Note};
use crate::package;
use crate::remembered;
use crate::session::{annotation_row, write_annotations, write_anomalies};
use crate::sessions::{is_zip, scan, State, Summary};
use crate::source::Source;
use crate::view::{self, Annotazione, Anomalie, Averages, Chart, Detail, Listing, Metric, Values};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Un comando successivo ha preso il posto di questo: non c'è nulla da mostrare.
pub const SUPERSEDED: &str = "Richiesta superata da un comando successivo.";

const NOT_SAVED: &str = "Non riesco a scrivere annotations.csv. La nota resta nel modulo: controlla spazio e permessi, poi riprova. I campioni non sono stati toccati.";
const NOT_REMOVED: &str =
    "Non riesco a scrivere annotations.csv. Controlla spazio e permessi, poi riprova.";
const READ_ONLY: &str = "Questa nota non si può modificare.";

const NOISE_NOT_SAVED: &str = "Non riesco a scrivere annotations.csv: il rumore non è stato segnato. Controlla spazio e permessi, poi riprova.";
const DECISION_NOT_SAVED: &str = "Non riesco a scrivere annotations.csv: la decisione non è stata salvata. Controlla spazio e permessi, poi riprova.";
const DISCARD_NOT_SAVED: &str = "Non riesco a scrivere anomalies.csv: la decisione non è stata salvata. Controlla spazio e permessi, poi riprova.";
const NOT_RECOVERABLE: &str = "Questa anomalia non si può recuperare: l'app oggi non la propone più e, di quando l'hai eliminata, restano solo ora e tipo. Resta tra le eliminate.";
const CHANGED: &str = "La sessione aperta è cambiata: nessuna modifica.";

/// Ciò che si fa di una proposta.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Discard,
    /// Torna "da decidere".
    Undo,
}

/// Ciò che si sceglie nella finestra Esporta e nel riquadro Shift.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Request {
    pub note: bool,
    pub medie: Option<Averages>,
    pub scarto_s: i64,
    pub filtro: bool,
}

/// Un'estrazione chiesta e non ancora fatta.
pub struct Extraction {
    order: u64,
    night: Arc<Night>,
}

#[derive(Default)]
pub struct Library(
    Mutex<Inner>,
    /* le annotazioni si scrivono una alla volta */ Mutex<()>,
    /* e anche le esportazioni */ Mutex<()>,
    /* il pacchetto in corso va fermato */ AtomicBool,
);

#[derive(Default)]
struct Inner {
    last_id: u64,
    /// La cartella scelta dall'utente; solo in memoria.
    path: Option<PathBuf>,
    list: Vec<(u64, Summary)>,
    night: Option<Arc<Night>>,
    /// Dove va il pacchetto ZIP, se l'utente ha scelto; se no accanto alla sessione.
    destination: Option<PathBuf>,
    /// L'ultimo pacchetto ZIP, con la sua sessione.
    package: Option<(String, PathBuf)>,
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
        self.load(order, only_session(path))
    }

    /// Estrae in `parent` la sessione `chiave`, aperta da ZIP, e apre la cartella nata.
    /// Se intanto è arrivato un altro comando, la cartella resta ma non si apre.
    /// Fissa la sessione `chiave` e l'ordine dei comandi, prima di chiedere dove estrarre:
    /// più sessioni di uno stesso ZIP hanno la stessa chiave.
    pub fn begin_extract(&self, chiave: &str) -> Result<Extraction, String> {
        let inner = self.lock();
        let night = inner.night.clone();
        let night = night.filter(|n| view::key(&n.summary) == chiave);
        Ok(Extraction {
            order: inner.opening,
            night: night.ok_or(CHANGED)?,
        })
    }

    /// Estrae in `parent` la sessione fissata, aperta da ZIP, e apre la cartella nata.
    /// Un comando arrivato prima della copia la annulla; arrivato durante, la cartella
    /// resta ma non si apre. `recording`: è in corso una registrazione.
    pub fn extract(
        &self,
        pending: Extraction,
        parent: &Path,
        recording: bool,
    ) -> Result<Detail, String> {
        if recording {
            return Err("Durante una registrazione non si estrae.".into());
        }
        let Extraction { order, night } = pending;
        if self.lock().opening != order {
            return Err(SUPERSEDED.into());
        }
        if !extract::unchanged(&night) {
            return Err(extract::ARCHIVE_CHANGED.into());
        }
        let folder = extract::extract(&night, parent, &|| {})?;
        let order = {
            let mut inner = self.lock();
            if inner.opening != order {
                return Err(SUPERSEDED.into());
            }
            inner.opening += 1;
            inner.opening
        };
        self.load(order, only_session(&folder))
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

    /// Senza `range`, istanti in millisecondi, si disegna tutta la notte.
    pub fn chart(
        &self,
        range: Option<(i64, i64)>,
        columns: usize,
        hrv: Metric,
        screened: bool,
        averages: Averages,
    ) -> Result<Chart, String> {
        check(averages)?;
        let Some(night) = self.night() else {
            return Err("Nessuna sessione aperta.".into());
        };
        let (from, to) = match range {
            None => view::bounds(&night),
            Some((da, a)) => view::window(&night, da, a),
        };
        let mut chart = view::draw(&night, from, to, columns, hrv, screened, averages);
        if to - from <= view::ORIGINAL_ECG_NS {
            let samples = night.ecg_samples(from, to).map_err(|_| {
                "Non riesco a leggere i campioni originali di questo intervallo.".to_string()
            })?;
            view::original_ecg(&mut chart, from, to, &samples);
        }
        Ok(chart)
    }

    /// I valori della sessione aperta all'istante `ms`.
    pub fn values(
        &self,
        ms: i64,
        hrv: Metric,
        screened: bool,
        ecg: bool,
    ) -> Result<Values, String> {
        let Some(night) = self.night() else {
            return Err("Nessuna sessione aperta.".into());
        };
        Ok(view::values(&night, ms, hrv, screened, ecg))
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
        self.save_annotation_at(chiave, id, inizio, fine, tipo, nota, (None, None))
    }

    /// Come `save_annotation`, con gli istanti in millisecondi di inizio e fine scelti
    /// sui grafici: nell'ora ripetuta il solo testo non dice quale passaggio.
    #[allow(clippy::too_many_arguments)]
    pub fn save_annotation_at(
        &self,
        chiave: &str,
        id: Option<u64>,
        inizio: &str,
        fine: &str,
        tipo: &str,
        nota: &str,
        istanti: (Option<i64>, Option<i64>),
    ) -> Result<Vec<Annotazione>, String> {
        if !matches!(tipo, "awakening" | "movement" | "manual") {
            return Err("Tipo di nota non valido.".into());
        }
        let night = self.annotate(chiave, NOT_SAVED, false, |night, notes, _| {
            let at = id.map(|id| position(notes, id)).transpose()?;
            let old = at.map(|at| &notes[at]);
            if old.is_some_and(|n| n.quality != "manual") {
                return Err(READ_ONLY.into());
            }
            let (start_ns, end_ns) = view::note_times(night, old, inizio, fine, istanti)?;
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
        })?;
        Ok(view::notes(&night))
    }

    pub fn remove_annotation(&self, chiave: &str, id: u64) -> Result<Vec<Annotazione>, String> {
        let night = self.annotate(chiave, NOT_REMOVED, false, |_, notes, _| {
            let at = position(notes, id)?;
            if notes[at].quality != "manual" {
                return Err(READ_ONLY.into());
            }
            notes.remove(at);
            Ok(())
        })?;
        Ok(view::notes(&night))
    }

    /// Ricorda lo Shift temporale della sessione `chiave`. Da ZIP non si ricorda.
    pub fn save_shift(&self, chiave: &str, seconds: i64) -> Result<(), String> {
        let _one_at_a_time = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let night = self.current(chiave)?;
        if night.summary.state != State::Completed {
            return Err("Lo Shift temporale accetta solo sessioni completate.".into());
        }
        match &night.summary.source {
            Source::Folder(folder) => Ok(remembered::save(folder, seconds)?),
            Source::Zip { .. } => Ok(()),
        }
    }

    /// Le anomalie della sessione `chiave`. Il rumore mancante si scrive prima.
    pub fn anomalies(&self, chiave: &str) -> Result<Anomalie, String> {
        if self.current(chiave)?.summary.state == State::Interrupted {
            return Err("Anomalie non disponibili per una sessione interrotta.".into());
        }
        let (night, error) = self.write_noise(chiave)?;
        Ok(view::anomalies(&night, error))
    }

    /// Il rumore degli eventi che manca in `annotations.csv` si scrive ora, se la
    /// sessione lo permette. Torna la notte e perché non è stato scritto.
    fn write_noise(&self, chiave: &str) -> Result<(Arc<Night>, Option<String>), String> {
        let night = self.current(chiave)?;
        if view::not_decidable(&night).is_some() || missing_noise(&night).is_empty() {
            return Ok((night, None));
        }
        let written = self.annotate(chiave, NOISE_NOT_SAVED, true, |night, notes, _| {
            for (start_ns, end_ns) in missing_noise(night) {
                let segment = view::segment_at(night, start_ns);
                notes.push(Note {
                    id: note_id(),
                    start_ns,
                    end_ns: Some(end_ns),
                    kind: "noise".into(),
                    text: String::new(),
                    quality: "automatic".into(),
                    segment,
                    row: String::new(),
                });
            }
            notes.sort_by_key(|n| n.start_ns);
            Ok(())
        });
        Ok(match written {
            Ok(next) => (next, None),
            Err(reason) => (night, Some(reason)),
        })
    }

    /// La tabella unica della sessione `chiave`, scritto prima il rumore.
    pub fn log(&self, chiave: &str) -> Result<Registro, String> {
        let (night, error) = self.write_noise(chiave)?;
        Ok(log::table(&night, error))
    }

    /// Scarta o rimette com'era la proposta di `signal` che inizia a
    /// `start_ns`. Scartare una confermata a mano la toglie anche dalle annotazioni.
    pub fn decide(
        &self,
        chiave: &str,
        signal: Signal,
        start_ns: i64,
        decision: Decision,
    ) -> Result<Anomalie, String> {
        let failed = DECISION_NOT_SAVED;
        let night = self.annotate(chiave, failed, true, |night, notes, discarded| {
            let kind = signal.kind();
            let confirmed = notes
                .iter()
                .position(|n| n.quality == "confirmed" && n.kind == kind && n.start_ns == start_ns);
            let gone = discarded
                .iter()
                .position(|d| d.0 == kind && d.1 == start_ns);
            let proposal = || {
                find(night)
                    .into_iter()
                    .find(|p| p.signal == signal && p.start_ns == start_ns)
                    .ok_or_else(|| "Questa proposta non c'è più.".to_string())
            };
            match decision {
                Decision::Undo => match (confirmed, gone) {
                    (Some(at), _) => drop(notes.remove(at)),
                    // Senza la proposta, togliere lo scarto la farebbe sparire.
                    (None, Some(at)) => {
                        proposal().map_err(|_| NOT_RECOVERABLE)?;
                        discarded.remove(at);
                    }
                    (None, None) => {}
                },
                // Con la confermata ancora scritta lo scarto si era fermato a metà: si finisce.
                Decision::Discard if gone.is_some() && confirmed.is_none() => {}
                Decision::Discard => {
                    // La confermata vale anche se la regola non la propone più.
                    match confirmed {
                        Some(at) => drop(notes.remove(at)),
                        None => {
                            proposal()?;
                        }
                    }
                    if gone.is_none() {
                        discarded.push((kind.into(), start_ns));
                    }
                }
            }
            Ok(())
        })?;
        Ok(view::anomalies(&night, None))
    }

    pub fn set_export_folder(&self, folder: Option<PathBuf>) {
        self.lock().destination = folder;
    }

    /// Dove andrà il pacchetto della sessione aperta.
    pub fn export_folder(&self) -> Option<PathBuf> {
        let inner = self.lock();
        inner
            .destination
            .clone()
            .or_else(|| match &inner.night.as_ref()?.summary.source {
                Source::Folder(folder) => folder.parent().map(Path::to_path_buf),
                Source::Zip { .. } => None,
            })
    }

    /// Crea il pacchetto ZIP della sessione `chiave` e ne torna il nome. `recording`:
    /// è in corso una registrazione.
    pub fn export_package(
        &self,
        chiave: &str,
        request: Request,
        recording: bool,
        progress: &dyn Fn(u8),
    ) -> Result<String, String> {
        if recording {
            return Err("Durante una registrazione non si esporta.".into());
        }
        let averages = request.medie.unwrap_or_default();
        check(averages)?;
        let offset_ns = request.scarto_s.checked_mul(1_000_000_000);
        let options = package::Options {
            notes: request.note,
            averages,
            offset_ns: offset_ns.ok_or("Shift temporale fuori dai limiti.")?,
            drop_backward_rr: request.filtro,
        };
        let _one_at_a_time = self.2.lock().unwrap_or_else(|e| e.into_inner());
        self.3.store(false, Ordering::Relaxed);
        // Nessuna nota a metà scrittura; poi la sessione resta questa fino alla fine.
        let night = {
            let _notes = self.1.lock().unwrap_or_else(|e| e.into_inner());
            self.current(chiave)?
        };
        let chosen = self.lock().destination.clone();
        let made = package::export_in(&night, &options, chosen.as_deref(), progress, &self.3)?;
        let name = made.file_name().unwrap_or_default().to_string_lossy();
        let name = name.into_owned();
        self.lock().package = Some((chiave.into(), made));
        Ok(name)
    }

    pub fn cancel_export(&self) {
        self.3.store(true, Ordering::Relaxed);
    }

    /// Prima di uscire: ferma l'esportazione e aspetta che abbia tolto il suo file
    /// provvisorio. Finché si tiene ciò che torna, non ne parte un'altra.
    pub fn stop_export(&self) -> MutexGuard<'_, ()> {
        self.cancel_export();
        self.2.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Il pacchetto creato per la sessione `chiave`.
    pub fn package_path(&self, chiave: &str) -> Option<PathBuf> {
        let inner = self.lock();
        let found = inner.package.as_ref().filter(|e| e.0 == chiave);
        found.map(|e| e.1.clone())
    }

    /// La sessione aperta, se è ancora quella che la pagina mostra.
    fn current(&self, chiave: &str) -> Result<Arc<Night>, String> {
        let night = self.night().filter(|n| view::key(&n.summary) == chiave);
        night.ok_or_else(|| CHANGED.into())
    }

    /// Cambia annotazioni e scartate su disco e poi in memoria, senza il blocco della
    /// libreria mentre si legge e si scrive. Con `decides` si lavora sulle anomalie,
    /// e conta anche `anomalies.csv`.
    fn annotate(
        &self,
        chiave: &str,
        failed: &str,
        decides: bool,
        change: impl FnOnce(&Night, &mut Vec<Note>, &mut Vec<(String, i64)>) -> Result<(), String>,
    ) -> Result<Arc<Night>, String> {
        let _one_at_a_time = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let night = self.current(chiave)?;
        let refused = if decides {
            view::not_decidable(&night)
        } else {
            view::not_annotatable(&night)
        };
        if let Some(reason) = refused {
            return Err(reason.into());
        }
        let Source::Folder(folder) = &night.summary.source else {
            return Err(failed.into());
        };
        unchanged(folder, "annotations.csv", &night.annotations_file, failed)?;
        if decides {
            unchanged(folder, "anomalies.csv", &night.discarded_file, failed)?;
        }
        let mut next = Night::clone(&night);
        change(&night, &mut next.annotations, &mut next.discarded)?;
        // Prima le scartate: se ci si ferma a metà, la conferma resta scritta e vale lei.
        if next.discarded != night.discarded {
            let content = write_anomalies(folder, &next.discarded)
                .map_err(|_| DISCARD_NOT_SAVED.to_string())?;
            next.discarded_file = Some(content);
        }
        if next.annotations != night.annotations {
            // Le righe non toccate tornano com'erano.
            let rows = next.annotations.iter().map(|n| match n.row.as_str() {
                "" => annotation_row(
                    n.start_ns, &n.kind, n.end_ns, &n.text, &n.quality, &n.segment,
                ),
                row => row.into(),
            });
            match write_annotations(folder, rows) {
                Ok(content) => next.annotations_file = Some(content),
                Err(_) => {
                    // Le scartate sono già su disco: in memoria come lì, o non si
                    // potrebbe riprovare senza riaprire la sessione.
                    next.annotations = night.annotations.clone();
                    self.keep(&night, next);
                    return Err(failed.into());
                }
            }
        }
        Ok(self.keep(&night, next))
    }

    /// `next` prende il posto di `night`, la sessione com'è ora su disco.
    fn keep(&self, night: &Arc<Night>, next: Night) -> Arc<Night> {
        let next = Arc::new(next);
        let mut inner = self.lock();
        // Se intanto la sessione è stata chiusa o cambiata, in memoria non c'è altro da fare.
        if inner.night.as_ref().is_some_and(|n| Arc::ptr_eq(n, night)) {
            inner.night = Some(next.clone());
        }
        next
    }

    /// Chiude la sessione e annulla le aperture ancora in corso.
    pub fn close(&self) {
        let mut inner = self.lock();
        inner.opening += 1;
        inner.night = None;
    }

    /// La sessione aperta, per il riquadro Shift.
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

/// La riga di una proposta confermata, in `annotations.csv` e nel pacchetto.
pub(crate) fn confirmed_note(night: &Night, p: &Proposal) -> Note {
    let unit = if p.signal == Signal::Hr { "bpm" } else { "ms" };
    let (value, median) = (p.value.round(), p.median.round());
    Note {
        id: note_id(),
        start_ns: p.start_ns,
        end_ns: p.end_ns,
        kind: p.signal.kind().into(),
        text: format!("{value} {unit}, mediana {median} {unit}"),
        quality: "confirmed".into(),
        segment: view::segment_at(night, p.start_ns),
        row: String::new(),
    }
}

/// Le sole ampiezze che la pagina offre.
fn check(averages: Averages) -> Result<(), String> {
    let seconds = |s: u32| (10..=300).contains(&s) && s % 10 == 0;
    if !averages.hr.into_iter().chain(averages.rr).all(seconds)
        || !averages.hrv.is_none_or(|n| matches!(n, 3 | 5 | 7 | 9))
    {
        return Err("Ampiezza non valida.".into());
    }
    Ok(())
}

/// Mai sopra a ciò che qualcun altro ha scritto nel frattempo.
fn unchanged(
    folder: &Path,
    name: &str,
    known: &Option<Vec<u8>>,
    failed: &str,
) -> Result<(), String> {
    let on_disk = match std::fs::read(folder.join(name)) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(failed.into()),
    };
    if on_disk != *known {
        return Err(format!("{name} è cambiato sul disco dopo l'apertura: non lo sovrascrivo. Riapri la sessione in Consultazione."));
    }
    Ok(())
}

/// I tratti di rumore degli eventi non ancora scritti.
fn missing_noise(night: &Night) -> Vec<(i64, i64)> {
    let mut noise = view::noise(night);
    noise.retain(|&(start, end)| !view::noted_noise(night, start, end));
    noise
}

fn position(notes: &[Note], id: u64) -> Result<usize, String> {
    let found = notes.iter().position(|n| n.id == id);
    found.ok_or_else(|| "Questa nota non c'è più.".into())
}

/// La sessione che sta in `path`, se è una sola.
fn only_session(path: &Path) -> Result<Summary, String> {
    let mut found = sessions(path, None)?;
    match found.pop() {
        Some(summary) if found.is_empty() => Ok(summary),
        _ => Err("Qui non c'è una sola sessione.".into()),
    }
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
