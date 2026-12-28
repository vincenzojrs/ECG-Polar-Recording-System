//! I file di una sessione, da una cartella o da un archivio ZIP.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use zip::result::ZipError;
use zip::ZipArchive;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Folder(PathBuf),
    Zip { archive: PathBuf, prefix: String },
}

impl Source {
    /// Nomi dei file, in ordine; quelli nascosti no.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        match self {
            Self::Folder(folder) => {
                for entry in fs::read_dir(folder)? {
                    if let Ok(name) = entry?.file_name().into_string() {
                        if !name.starts_with('.') {
                            names.push(name);
                        }
                    }
                }
            }
            Self::Zip { archive, prefix } => {
                let zip = open_zip(archive)?;
                for entry in zip.file_names() {
                    let entry = entry.map_err(zip_error)?;
                    if let Some(rest) = entry.strip_prefix(prefix.as_str()) {
                        if !rest.is_empty() && !rest.contains('/') && !rest.starts_with('.') {
                            names.push(rest.to_string());
                        }
                    }
                }
            }
        }
        names.sort();
        Ok(names)
    }

    /// Apre in sola lettura il file `name`, uno di quelli di `names`, e lo passa a `f`.
    pub fn read(
        &self,
        name: &str,
        f: &mut dyn FnMut(&mut dyn BufRead) -> io::Result<()>,
    ) -> io::Result<()> {
        match self {
            Self::Folder(folder) => f(&mut BufReader::new(File::open(folder.join(name))?)),
            Self::Zip { archive, prefix } => {
                let mut zip = open_zip(archive)?;
                let full = format!("{prefix}{name}");
                let entry = zip.by_name(&full).map_err(zip_error)?;
                let mut reader = BufReader::new(entry);
                f(&mut reader)
            }
        }
    }
}

pub(crate) fn open_zip(archive: &Path) -> io::Result<ZipArchive<BufReader<File>>> {
    let file = File::open(archive)?;
    ZipArchive::new(BufReader::new(file)).map_err(zip_error)
}

pub(crate) fn zip_error(err: ZipError) -> io::Error {
    match err {
        ZipError::Io(e) => e,
        ZipError::FileNotFound => io::Error::from(io::ErrorKind::NotFound),
        ZipError::UnsupportedArchive(msg)
            if msg.contains("Password")
                || msg.contains("password")
                || msg.contains("encrypted") =>
        {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "L'archivio ZIP è protetto da password.",
            )
        }
        ZipError::UnsupportedArchive(_) => io::Error::new(
            io::ErrorKind::InvalidData,
            "L'archivio ZIP usa un formato non supportato.",
        ),
        _ => io::Error::new(
            io::ErrorKind::InvalidData,
            "L'archivio ZIP è rovinato o non valido.",
        ),
    }
}
