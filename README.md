# MarsDisplay

Controller leggero per il display IPS **360×960** del case **Mars Gaming MC-3TCORELCD**, scritto in Rust, solo Windows. Supporta i controller **HLVMAX seriale `33C3:F101`** e **MacroSilicon MS9132 `345F:9132`** (modalità `Auto` con riconnessione automatica).

## Sensori

| Dato | Sorgente |
|---|---|
| Temperatura e consumo CPU | **MSI Afterburner** (memoria condivisa `MAHMSharedMemory`), in alternativa **HWiNFO** (`Shared Memory Support`) |
| GPU NVIDIA | NVML (driver NVIDIA); per altre GPU Afterburner o HWiNFO |
| Carico e frequenza CPU | contatori PDH di Windows (gli stessi di Gestione attività) |
| RAM, disco C:, rete | API di Windows (solo schede fisiche, niente doppi conteggi) |
| Modello CPU, core/thread, scheda madre | registro di Windows (il chipset si ricava dal nome della scheda madre) |
| Tipo e velocità reale della RAM | tabella SMBIOS (`GetSystemFirmwareTable`) |
| Clock GPU e memoria, bus PCIe | NVML |
| Processi | elenco processi di Windows |
| Meteo | Open-Meteo (nessuna chiave) |
| Musica | Windows (GSMTC): Spotify, YouTube Music, YouTube nel browser |

Non servono privilegi di amministratore né driver di MarsDisplay. In Afterburner: *Impostazioni → Monitoraggio*, attiva **CPU temperature** e **CPU power** (il grafico può restare nascosto). Afterburner deve essere aperto, anche ridotto a icona.

Diagnostica: `mars-display.exe --sensors` mostra cosa arriva da ogni sorgente.

## Schermata

Layout "Telemetria · Fasce", tema scuro (predefinito) o chiaro: ora e meteo con icona; CPU con gauge della temperatura (zona arancione oltre 80 °C) e carico sull'anello interno; scheda madre con chipset, bus GPU e processi; GPU con clock e VRAM; memoria con tipo e velocità reale; disco C:; rete; brano in riproduzione.

La finestra delle impostazioni usa gli stessi colori del pannello e segue il tema scelto: anteprima a sinistra, a destra le fasce Pannello, Meteo, Collegamento e Sistema.

## Consumi

Il pannello viene ridisegnato solo quando cambia qualcosa (dati una volta al secondo, musica, meteo, impostazioni), in meno di un millisecondo. Le parti fisse sono disegnate una volta e copiate; si torna a 15–60 FPS solo con una GIF di sfondo o un titolo lungo che scorre. Senza pannello collegato e con la finestra chiusa non si disegna nulla.

## Build

```powershell
cargo build --release                          # con console (diagnostica)
cargo build --release --features gui-subsystem # senza console, per l'uso quotidiano
```

## Struttura

```
src/
  main.rs            avvio e comandi da riga di comando
  app.rs             stato condiviso e ciclo di rendering del pannello
  config.rs          config.toml (%APPDATA%\MarsDisplay o accanto all'exe)
  autostart.rs       avvio con Windows (registro HKCU\…\Run)
  util.rs            funzioni condivise
  telemetry/         sensori: afterburner, hwinfo, nvml, system, ping, meteo
  media/             brano in riproduzione (tipi + lettura da Windows in gsmtc.rs)
  display/           HLVMAX (JPEG su seriale) e MS9132 (libusb0)
  render/            disegno del pannello: panel (layout), draw, icons, text, theme, background
  ui/                tray e finestra impostazioni
assets/fonts/        Google Sans Flex (SIL OFL 1.1, vedi OFL.txt), incorporato nell'exe
```

## Verifica con il case reale

1. Collega l'header USB del pannello e controlla con `mars-display.exe --list-devices`.
2. Avvia `mars-display.exe`: in `Auto` trova da solo `33C3:F101` (o MS9132 se c'è `libusb0.dll`).
3. Porta COM o orientamento diversi: dalla finestra impostazioni o da `config.toml`.
