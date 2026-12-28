//! I file di una sessione, da una cartella.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Folder(PathBuf),
}

impl Source {
    /// Nomi dei file, in ordine; quelli nascosti no.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let Self::Folder(folder) = self;
        let mut names = Vec::new();
        for entry in fs::read_dir(folder)? {
            if let Ok(name) = entry?.file_name().into_string() {
                if !name.starts_with('.') {
                    names.push(name);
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
        let Self::Folder(folder) = self;
        f(&mut BufReader::new(File::open(folder.join(name))?))
    }
}
