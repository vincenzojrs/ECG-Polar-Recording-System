//! Lettura a flusso dei CSV di sessione, come Sources/TimeShift.swift: virgolette
//! raddoppiate, a capo CR, LF o CRLF.

use std::io::{self, BufRead};

/// Passa a `row` una riga alla volta, intestazione compresa. Anche l'ultima riga senza
/// a capo arriva, e un file vuoto dà una riga con un solo campo vuoto.
pub fn read(
    input: &mut dyn BufRead,
    name: &str,
    row: &mut dyn FnMut(Vec<String>) -> io::Result<()>,
) -> io::Result<()> {
    parse(input, name, row, false).map(drop)
}

/// Cerca `columns` per nome nell'intestazione e passa a `row` quei campi, nello stesso
/// ordine. Una riga finale senza a capo è troncata, anche se sembra valida: si scarta.
/// `true` se in coda restano virgolette aperte: in un file senza testi tra virgolette
/// non è un troncamento, il file è rovinato.
pub fn table(
    input: &mut dyn BufRead,
    name: &str,
    columns: &[&str],
    row: &mut dyn FnMut(&[&str]) -> io::Result<()>,
) -> io::Result<bool> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Riga non valida in {name}."),
        )
    };
    let mut header: Option<(usize, Vec<usize>)> = None;
    let mut add = |fields: Vec<String>| match &header {
        None => {
            let found = columns
                .iter()
                .map(|column| fields.iter().position(|f| f == column))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(invalid)?;
            header = Some((fields.len(), found));
            Ok(())
        }
        Some((length, found)) => {
            if fields.len() != *length {
                return Err(invalid());
            }
            row(&found.iter().map(|&i| &*fields[i]).collect::<Vec<_>>())
        }
    };
    let open = parse(input, name, &mut add, true)?;
    header.map(|_| open).ok_or_else(invalid)
}

/// Con `complete_only` arrivano solo le righe chiuse da un a capo, e le virgolette
/// aperte in coda non sono un errore ma il valore restituito.
fn parse(
    input: &mut dyn BufRead,
    name: &str,
    row: &mut dyn FnMut(Vec<String>) -> io::Result<()>,
    complete_only: bool,
) -> io::Result<bool> {
    let invalid =
        |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{what} in {name}."));
    let mut emit = |fields: &mut Vec<Vec<u8>>| {
        let fields = fields
            .drain(..)
            .map(String::from_utf8)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| invalid("Testo non UTF-8"))?;
        row(fields)
    };
    let (mut field, mut fields) = (Vec::new(), Vec::new());
    let mut any_row = false;
    let (mut quoted, mut quote_seen, mut after_quote, mut skip_lf) = (false, false, false, false);
    loop {
        let chunk = input.fill_buf()?;
        if chunk.is_empty() {
            break;
        }
        for &byte in chunk {
            if std::mem::take(&mut skip_lf) && byte == b'\n' {
                continue;
            }
            if quoted {
                if quote_seen {
                    quote_seen = false;
                    if byte == b'"' {
                        field.push(byte);
                        continue;
                    }
                    (quoted, after_quote) = (false, true);
                } else {
                    match byte {
                        b'"' => quote_seen = true,
                        _ => field.push(byte),
                    }
                    continue;
                }
            }
            if after_quote && !matches!(byte, b',' | b'\n' | b'\r') {
                return Err(invalid("Testo dopo le virgolette"));
            }
            match byte {
                b'"' => {
                    if !field.is_empty() || after_quote {
                        return Err(invalid("Virgolette fuori posto"));
                    }
                    quoted = true;
                }
                b',' => fields.push(std::mem::take(&mut field)),
                b'\n' | b'\r' => {
                    fields.push(std::mem::take(&mut field));
                    emit(&mut fields)?;
                    any_row = true;
                    skip_lf = byte == b'\r';
                }
                _ => field.push(byte),
            }
            after_quote = false;
        }
        let length = chunk.len();
        input.consume(length);
    }
    let open = quoted && !quote_seen;
    if complete_only {
        return Ok(open);
    }
    if open {
        return Err(invalid("Virgolette non chiuse"));
    }
    // Ultima riga senza a capo, oppure file vuoto.
    if !field.is_empty() || !fields.is_empty() || !any_row {
        fields.push(field);
        emit(&mut fields)?;
    }
    Ok(false)
}
