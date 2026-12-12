# MarsDisplay

Controller nativo Windows ultra-leggero scritto in Rust per il display IPS **360×960** del case **Mars Gaming MC-3TCORELCD** (con supporto automatico sia per controller **HLVMAX seriale `33C3:F101`** sia per **MacroSilicon MS9132 `345F:9132`**).

## Caratteristiche principali

- **Design Minimal Apple Liquid Glass** (4 preset curati: `Frost Light`, `Midnight Glass`, `Burgundy Glass`, `Emerald Glass`, più supporto sfondi personalizzati statici e **GIF animate** con velo regolabile).
- **System Tray + Finestra Desktop on-demand**: finestra ridimensionabile e massimizzabile con pulsanti semaforo stile Apple in alto a destra; quando chiusa in tray viene distrutta (`DestroyWindow`) azzerando l'uso di memoria grafica in background.
- **Telemetria completa in tempo reale**:
  - **CPU Temperatura (°C) e Consumo reale (Watt)** letti direttamente dai registri hardware tramite **PawnIO** (`AMDFamily17` SMN/RAPL e `IntelMSR` DTS/RAPL, richiede privilegi Admin) oppure tramite **HWiNFO Shared Memory** (`HWiNFO_SENS_SM2`).
  - **GPU NVIDIA** tramite `nvml.dll` caricata dinamicamente (carico, temperatura, VRAM, Watt, ventola).
  - **RAM, Disco principale e Rete** (velocità Down/Up + **Ping ICMP** in tempo reale).
  - **Meteo integrato** nell'header accanto a ora e data (configurabile per città via Open-Meteo, con temperatura attuale, condizione e min/max).
- **Now Playing integrato (Windows GSMTC)**: pillola orizzontale in basso con riconoscimento piattaforma (`Spotify`, `YouTube Music`, `YouTube`), copertina arrotondata, scorrimento titolo/artista e stato minimale pulito quando non c'è riproduzione attiva.
- **Backend hardware intercambiabili**:
  - `HLVMAX` (`33C3:F101`, COM virtuale a 2 Mbaud, header binario da 60 byte + JPEG baseline 4:2:0).
  - `MS9132` (`345F:9132`, caricamento dinamico `libusb0.dll`, RGB888 / UYVY).
  - Modalità `Auto` con hot-plug e coda drop-frame a 1 slot.

## Build

```powershell
# Build con console CLI (utile per test e diagnostica)
cargo build --release --offline

# Build finale silenzioso per uso quotidiano / avvio con Windows (nessuna finestra console)
cargo build --release --offline --features gui-subsystem
```

## Verifica con il case reale (quando arriva)

1. Collega l'header USB interno del pannello e verifica in **Gestione Dispositivi** o con:
   ```powershell
   .\target\release\mars-display.exe --list-devices
   ```
2. Avvia `mars-display.exe` — in modalità `Auto` rileverà automaticamente `33C3:F101` (o `MS9132` se presente `libusb0.dll`).
3. Se il pannello usa una porta COM diversa o un orientamento ruotato, selezionalo dalla finestra impostazioni o da `%APPDATA%\MarsDisplay\config.toml`.
