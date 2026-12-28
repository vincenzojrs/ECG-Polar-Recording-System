//! Lettura dei CSV di sessione.

use polarpap::csv;
use std::io;

fn rows(text: &[u8]) -> io::Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    csv::read(&mut &text[..], "prova.csv", &mut |row| {
        rows.push(row);
        Ok(())
    })?;
    Ok(rows)
}

#[test]
fn virgolette_e_a_capo() {
    assert_eq!(
        rows(b"a,b\r\n\"x,\"\"y\"\"\nz\",2\r3,").unwrap(),
        [vec!["a", "b"], vec!["x,\"y\"\nz", "2"], vec!["3", ""]]
    );
}

#[test]
fn file_vuoto_da_una_riga_vuota() {
    assert_eq!(rows(b"").unwrap(), [vec![""]]);
}

#[test]
fn errori_con_il_nome_del_file() {
    for (text, message) in [
        (&b"\"a\"b"[..], "Testo dopo le virgolette in prova.csv."),
        (b"a\"", "Virgolette fuori posto in prova.csv."),
        (b"\"a", "Virgolette non chiuse in prova.csv."),
        (b"\xff\n", "Testo non UTF-8 in prova.csv."),
    ] {
        assert_eq!(rows(text).unwrap_err().to_string(), message);
    }
}
