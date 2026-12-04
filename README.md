# Luminosità automatica

Piccolo demone per Windows (Rust) che usa la webcam come sensore di luce ambientale ogni 60 s e regola la luminosità del pannello interno via WMI. Nessun file salvato, nessuna rete.

## Come funziona

- Mappa la luminosità media del fotogramma (`LUMA_BUIO..LUMA_LUCE`) sulla percentuale schermo (`MIN..MAX`).
- **Pausa su modifica manuale** (commit `d90e121`, tag `v0.2`): se cambi la luminosità manualmente (anche di ±1%), l'automatico va in pausa e riparte solo dopo 2 letture consecutive con una variazione di luce ambiente ≥ `SOGLIA_SBLOCCO`.

## Uso e taratura

- **Debug / taratura:** `cargo run` apre una console con i log ogni 5 s per regolare `LUMA_BUIO`, `LUMA_LUCE`, `MIN`, `MAX` e `SOGLIA_SBLOCCO` in `src/main.rs`.
- **Release (invisibile):** `cargo build --release`, chiudi eventuale `luminosita.exe` attivo e usa `target\release\luminosita.exe`.
- **Avvio automatico:** aggiungi una voce in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (per rimuoverla: Gestione attività → App di avvio → Disattiva).
- **Nota build:** usa `windows` `0.58` (versioni più recenti richiedono `dlltool`/`as` con toolchain GNU).
