# Informativa sulla privacy di Renvo

Ultimo aggiornamento: 21 dicembre 2026

Renvo è un browser gratuito e open source. Questa informativa spiega quali dati restano sul tuo
computer e quali richieste di rete Renvo fa da sé, cioè non perché tu stai visitando un sito.
È scritta secondo il Regolamento (UE) 2016/679 (GDPR) e il Codice privacy italiano
(D.Lgs. 196/2003, modificato dal D.Lgs. 101/2018).

## In breve

- **Nessuna telemetria.** Renvo non invia statistiche d'uso, rapporti sugli arresti anomali,
  identificativi o cronologia a nessuno, autore compreso.
- **Nessun account e nessun server di Renvo.** L'autore di Renvo non riceve e non conserva dati
  personali degli utenti, quindi non è "titolare del trattamento" per l'uso del browser.
- **Tutto resta sul tuo PC**: cronologia, cookie, impostazioni e dati dei siti stanno nella cartella
  del profilo (`%APPDATA%\Renvo`) e puoi cancellarli quando vuoi.

## Dati salvati sul tuo computer

| Dato | Dove | Come cancellarlo |
|---|---|---|
| Cronologia e suggerimenti dalla cronologia | profilo Renvo | Impostazioni › Privacy › Cancella dati, oppure non registrare la cronologia |
| Cookie, cache e archiviazione dei siti | profilo Renvo | Cancella dati; opzione "Elimina cookie e dati alla chiusura" |
| Impostazioni e schede da riaprire | profilo Renvo | disinstallando Renvo e cancellando `%APPDATA%\Renvo` |
| Contatori del blocco tracker | profilo Renvo | Cancella dati |
| Icone dei siti visitati (cartella `favicons`) | profilo Renvo | si cancellano con la cronologia |

La **finestra anonima** non scrive niente su disco: alla chiusura non resta traccia.

## Richieste di rete che Renvo fa da sé

1. **Controllo degli aggiornamenti** (GitHub, Inc.): all'avvio e ogni 30 minuti Renvo scarica
   `latest.json` dalle release del progetto su `github.com` e, se c'è una versione nuova, l'installer.
   GitHub riceve l'indirizzo IP e l'intestazione `Renvo/<versione>`. Si disattiva in
   Impostazioni › Generale › Aggiornamenti di Renvo. Informativa di GitHub:
   <https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement>
2. **Aggiornamento delle liste di filtri** (EasyList, EasyPrivacy e Fanboy Social su `easylist.to`,
   EasyList Cookie su `secure.fanboy.co.nz`, uBlock Origin su `raw.githubusercontent.com`): le liste per bloccare tracker e pubblicità vengono riscaricate
   periodicamente. I server ricevono l'indirizzo IP. Non avviene nella finestra anonima.
3. **Suggerimenti di ricerca** (il motore di ricerca che hai scelto): mentre scrivi nella barra
   degli indirizzi, il testo viene inviato al motore per avere i suggerimenti, come in Firefox.
   Si disattiva in Impostazioni › Ricerca. Nella finestra anonima è spento, salvo che tu lo attivi.
4. **Icone dei siti** (i siti stessi): per mostrare nella pagina iniziale l'icona di un sito già
   presente nella tua cronologia, e nelle impostazioni quella dei motori di ricerca, Renvo la chiede
   una sola volta al sito (`/favicon.ico` o l'icona indicata nella pagina) e la salva nel profilo.
   Il sito riceve l'indirizzo IP e l'intestazione `Renvo`, senza cookie. Non avviene nella finestra anonima.

Quando visiti un sito, quel sito (e i servizi che incorpora, se non bloccati) riceve i dati che
riceverebbe con qualsiasi browser: per quel trattamento è titolare il gestore del sito.

## Protezioni attive

Renvo blocca tracker, pubblicità e pop-up indesiderati, toglie dagli indirizzi i parametri di
tracciamento (`utm_*`, `fbclid`, ...), invia il segnale Global Privacy Control e porta le
connessioni su HTTPS quando il sito lo supporta.

## I tuoi diritti

Poiché i dati restano sul tuo dispositivo, li controlli direttamente tu: puoi consultarli,
esportarli copiando la cartella del profilo, e cancellarli in qualsiasi momento. Per i trattamenti
dei servizi esterni elencati sopra (GitHub, EasyList, motori di ricerca) i diritti degli
articoli 15-22 del GDPR si esercitano verso quei titolari. Puoi sempre proporre reclamo al
Garante per la protezione dei dati personali (<https://www.garanteprivacy.it>).

## Contatti

Domande e segnalazioni: <https://github.com/RenvoBrowser/renvo/issues>
