# PP-13: Medie mobili - piano

## Contesto

In parole semplici: una linea smussata sopra battito, R-R e HRV fa leggere la tendenza della notte. L'originale resta visibile e i file non cambiano.

Issue #15, blocco #12 chiuso. Criteri: la curva originale resta visibile; le interruzioni non vengono colmate; risultati uguali a un calcolo indipendente. Specifica: `docs/design/brief.md` 4.3 e wireframe `Post-Media.html`, `Post-Nessuna.html`, `Post-DaZIP.html`, `Post-Interrotta.html`.

## Decisioni del proprietario (29/12/2026)

1. Ampiezze: battito e R-R 30 s, 1 min (iniziale), 5 min; HRV 3 (iniziale) o 5 finestre.
2. Finestra centrata.
3. Ai bordi e accanto alle interruzioni la finestra si accorcia; la media non attraversa mai un'interruzione.
4. I tratti "Dati non validi" non entrano nella media e la interrompono.

## La regola

- **Battito e R-R**: per ogni punto originale a tempo `t`, media semplice dei punti a distanza al massimo metà ampiezza da `t` (estremi compresi), presi solo dallo stesso tratto. Un tratto finisce al cambio di `connection_segment`, dopo più di 4 s senza punti, o a un tratto non valido. I punti da `invalid_data_start` (compreso) a `invalid_data_end` (escluso) non hanno media e non contano.
- **HRV**: media del valore scelto sulla finestra di 5 minuti e sulle 1 (su 3) o 2 (su 5) prima e dopo, dello stesso tratto. Un tratto finisce dove finisce quello della curva originale (finestra senza valore, buco, interruzione). Una finestra che tocca un tratto non valido non ha media e interrompe il tratto.
- La media si calcola sui dati completi e solo dopo si riduce per il disegno. Il costo cresce in modo lineare con i punti.
- R-R: gli stessi valori della curva originale, senza filtri aggiuntivi. HRV: "Valore" e "Calcolata su" come in Consultazione.

## Perimetro

- Nuova area Postprocessing con il solo strumento Media mobile, sull'intera notte (nessun comando di intervallo, come nel wireframe).
- Annotazioni, Anomalie ed Esportazione EDF+ restano disattivate.
- La sessione aperta è la stessa di Consultazione e Shift. Senza sessione: "Nessuna sessione aperta". Sessioni da ZIP e interrotte: la media si vede. "Estrai in una cartella" è fuori (issue #43).
- L'ECG non si smussa. La scelta delle ampiezze non si ricorda tra un avvio e l'altro.
- Nessuna dipendenza nuova. `schema_version` 1 e `Sources/` non cambiano.

## Punti di test

- `view::chart` (o la funzione che la pagina riceve tramite `Library`): curve originali invariate, curve della media.
- Calcolo indipendente: uno script Python con la sola libreria standard calcola i valori attesi da dati sintetici, inclusi buchi, cambio di collegamento e tratto non valido. Il test Rust li confronta.
- La pagina si prova a mano: elenco in `app/README.md`.

## Attività

1. Media di battito e R-R in Rust: prima il test con il riferimento Python, poi il codice.
2. Media dell'HRV, stesso modo.
3. Schermata Postprocessing, riusando il disegno dei grafici di Consultazione: originale grigio sottile, media scura spessa, legenda e testi del wireframe.
4. `app/README.md`: descrizione, prova a mano, limiti.
