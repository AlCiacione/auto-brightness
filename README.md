# Auto Brightness

Lightweight Windows daemon (Rust) that uses your webcam as an ambient light sensor every 60 s and adjusts the internal display brightness via WMI. No files written, no network traffic.

## How it works

- Maps average frame luma (`LUMA_BUIO..LUMA_LUCE`) to screen brightness (`MIN..MAX` %).
- **Manual override pause** (commit [`d90e121`](https://github.com/AlCiacione/luminosita-automatica/commit/d90e121), tag `v0.2`): if you change brightness manually (even by ±1%), auto-adjustment pauses and resumes only after 2 consecutive readings with an ambient luma shift ≥ `SOGLIA_SBLOCCO`.

## Usage & Calibration

- **Debug / calibration:** `cargo run` opens a console logging readings every 5 s so you can tune `LUMA_BUIO`, `LUMA_LUCE`, `MIN`, `MAX`, and `SOGLIA_SBLOCCO` in `src/main.rs`.
- **Release (headless):** `cargo build --release`, stop any running `luminosita.exe`, and run `target\release\luminosita.exe`.
- **Autostart:** add an entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (to disable: Task Manager → Startup apps → Disable).
- **Build note:** pinned to `windows` `0.58` (newer versions require `dlltool`/`as` on the GNU toolchain).
