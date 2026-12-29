# Stile di PolarPAP 2.0

"Grigi e azzurro", comune a SleepGuardian e scelto dal proprietario il 27 dicembre 2026. Regole, componenti e catalogo stanno in [SleepGuardian, docs/design](https://github.com/vincenzojrs/SleepGuardian/tree/main/docs/design). Qui ci sono solo le scelte di PolarPAP. L'originale di questi token e di queste regole è ancora nella [PR #112 di vincenzojrs/SleepGuardian](https://github.com/vincenzojrs/SleepGuardian/pull/112), non su `main`.

- **Valori:** `app/ui/tokens.css` e `app/ui/fonts/` sono copie identiche di quelli di SleepGuardian (`app/tokens.css`, `app/fonts/`). Si cambiano lì e poi si ricopiano. Nel resto dell'app nessun colore scritto a mano, nemmeno nel canvas.
- **Azione principale:** "Avvia registrazione" in Registrazione, "Esporta" in Consultazione. "Collega" è l'azione di contesto della scheda Fascia.
- **Viste:** Registrazione e Consultazione, in un menu a sinistra. Postprocessing e Shift sono confluiti in Consultazione (29/12/2026).
- **Grafici:** cursore, zoom e gesti sono quelli di SleepGuardian; dettagli nel [brief](brief.md), 4.2. Etichetta del valore con `raggio-scheda`, dell'ora con `raggio-pillola`, entrambe su `superficie`; area di zoom in `accento` al 20%.
- **Schermate:** [prototipo](prototipo/README.md), nei due temi.
- **Dati:** ECG, battito, R-R e HRV in `dato-rosa`, che è un grigio. L'azzurro va su annotazioni e istante scelto.
- **Carattere:** Plus Jakarta Sans, licenza SIL OFL 1.1 (`app/ui/fonts/OFL.txt`).

| Livello | Aspetto |
|---|---|
| Informazione | Scheda normale |
| Attenzione (`warn`) | Fondo `avviso-fondo`, bordo tratteggiato |
| Allarme sul segnale (stato `alert`), per esempio ECG interrotto | Fondo `avviso-fondo`, bordo continuo |
| Errore (`alert` altrove): scrittura, copia, scarto non valido | Fondo `errore-fondo`, bordo continuo |

Il testo dice sempre che cosa è successo: il colore non basta.
