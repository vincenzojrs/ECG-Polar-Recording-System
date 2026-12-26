# PolarPAP 2.0 (in sviluppo)

App Tauri che collega un Polar H10 e mostra ECG, battito, contatto e batteria. Non registra ancora: per registrare si usa PolarPAP (cartella principale della repository). Non è per diagnosi.

La versione Windows si compila nei controlli automatici ma **non è provata**.

## Compilare e avviare (Mac)

Servono Rust (1.88 o successivo), gli strumenti a riga di comando di Xcode e la CLI di Tauri (`cargo install tauri-cli --version "^2" --locked`). Dalla cartella `app/`:

```sh
cargo tauri build --bundles app
open "src-tauri/target/release/bundle/macos/PolarPAP 2.0.app"
```

L'app va avviata dal pacchetto `.app`: contiene la descrizione dell'uso del Bluetooth che macOS richiede. La firma è locale ("ad hoc"), quindi dopo una nuova compilazione macOS può chiedere di nuovo il permesso.

Test, da `app/src-tauri/`: `cargo test --locked`.

## Prova con la fascia

Prima di iniziare chiudi PolarPAP e le altre app che usano la fascia. Indossa la fascia con gli elettrodi umidi.

1. Al primo "Cerca" macOS chiede il permesso Bluetooth: consenti. Se la ricerca non parte, premi di nuovo "Cerca".
2. La fascia compare nell'elenco con nome e dBm. La ricerca si ferma da sola dopo 20 secondi; "Ferma ricerca" la interrompe prima.
3. "Collega": lo stato passa da "Preparazione ECG" a "Pronta"; compaiono ECG, battito, contatto e batteria.
4. Solleva la fascia dalla pelle: il contatto diventa "Controlla la fascia" o non disponibile.
5. "Scollega": stato "Disconnessa", valori "non disponibile".
6. Ricollega, poi togli la fascia o allontanati: dopo la perdita del collegamento lo stato è "Disconnessa" e si può cercare di nuovo. Non c'è riconnessione automatica.
7. Spegni il Bluetooth e premi "Cerca": "Bluetooth spento".
8. Riaccendi il Bluetooth, collega la fascia e chiudi l'app a fascia collegata. Riaprila: "Cerca" deve ritrovare la fascia e "Collega" deve riportare a "Pronta".
