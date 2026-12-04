# Luminosità automatica

Ogni 60 s accende la webcam per circa un secondo, misura la luce media e regola la luminosità dello schermo. Nessun file salvato, nessuna rete.

- **Tarare la curva:** modifica `LUMA_BUIO`, `LUMA_LUCE`, `MIN`, `MAX` in `src/main.rs`. Con `cargo run` si apre una console con i valori misurati ogni 5 s.
- **Aggiornare l'exe in avvio automatico:** `cargo build --release`, chiudi `luminosita.exe` dal Task Manager, poi copia `target\release\luminosita.exe` in questa cartella.
- **Avvio automatico:** voce `LuminositaAutomatica` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Per toglierlo: Task Manager → App di avvio → disattiva, oppure
  `Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name LuminositaAutomatica`
- **Nota build:** si usa `windows` 0.58 perché le versioni più nuove, con il toolchain GNU, richiedono `dlltool`/`as` che qui non ci sono.
