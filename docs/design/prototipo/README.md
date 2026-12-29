# PolarPAP 2.0 - prototipo

In parole semplici: le schermate da cui partire per il codice. Il lavoro sulla notte, dalle annotazioni all'esportazione, sta tutto in Consultazione.

Apri `index.html` in un browser. Non serve la rete. Colori e carattere vengono da `app/ui/tokens.css`; il tema segue quello del dispositivo. Dati e nomi sono inventati.

| Dettaglio di una notte | Tema scuro | Tutto aperto |
|---|---|---|
| ![Dettaglio](screenshot/Cons-Dettaglio.png) | ![Dettaglio, tema scuro](screenshot/Cons-Dettaglio-Scuro.png) | ![Tutto aperto](screenshot/Cons-Dettaglio-Aperto.png) |

![Finestra Esporta](screenshot/Cons-Esporta.png)

Per scrivere il codice si parte dal [piano di consegna](../../superpowers/plans/2026-12-29-consultazione-unica.md).

## Da sapere

- Sono pagine ferme: i comandi non rispondono. Gesti, limiti e testi sono nel [brief](../brief.md), 4.2 e 4.3.
- `stile.css` serve solo a queste pagine: è una traccia, non sostituisce `app/ui/style.css`.
- Dalla finestra minima di 900 px in su la struttura non cambia.
- Registrazione ha gli stessi riquadri di prima; cambia solo il menu, che ha due voci.

## Che cosa cambia rispetto all'app di oggi

| Oggi | Prototipo |
|---|---|
| Quattro aree | Due: Registrazione e Consultazione |
| Annotazioni, anomalie e medie in Postprocessing | In Consultazione: una tabella sola, medie in ogni grafico |
| Shift crea una cartella `_shifted` | Shift imposta lo scarto, "Esporta" lo applica |
| Esportazione EDF+ | Tolta. "Esporta" crea un solo ZIP per SleepGuardian, sempre con i segnali originali |
| Campi "Da" e "A" | Durate, gesti e cursore di SleepGuardian |

La copia con scarto creata allo stop della registrazione resta com'è.
