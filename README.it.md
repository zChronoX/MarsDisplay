<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/banner-dark.svg">
  <img src="docs/banner-light.svg" alt="MarsDisplay" width="100%">
</picture>

[English](README.md) · **Italiano**

[![Release](https://img.shields.io/github/v/release/zChronoX/MarsDisplay?style=flat-square&label=Release&color=15181C)](https://github.com/zChronoX/MarsDisplay/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-15181C?style=flat-square&logo=windows&logoColor=white)](#requisiti)
[![Rust](https://img.shields.io/badge/Rust-native-15181C?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/License-MIT-15181C?style=flat-square)](LICENSE)

Un sostituto leggero del software originale per il display del case **Mars Gaming MC-3TCORELCD**.<br>
Un solo eseguibile, nessuna installazione, nessun permesso di amministratore.

</div>

---

<table>
  <tr>
    <td align="center" width="25%"><img src="docs/panel-dark.png" alt="Pannello, tema scuro" width="100%"></td>
    <td align="center" width="25%"><img src="docs/panel-light.png" alt="Pannello, tema chiaro" width="100%"></td>
    <td align="center" width="50%"><img src="docs/settings-dark.png" alt="Finestra delle impostazioni" width="100%"></td>
  </tr>
  <tr>
    <td align="center"><sub>Pannello · scuro</sub></td>
    <td align="center"><sub>Pannello · chiaro</sub></td>
    <td align="center"><sub>Impostazioni con anteprima dal vivo</sub></td>
  </tr>
</table>

<sub>Le immagini sono in inglese; con Windows in italiano l'interfaccia è in italiano.</sub>

## Funzioni

- **Gauge di CPU e GPU** con temperatura, carico, potenza e clock; la scala diventa arancione oltre gli 80 °C.
- **Il tuo hardware per nome**: modello e core della CPU, scheda madre e chipset, tipo di RAM con la velocità reale, bus della GPU.
- **Memoria, disco C:, rete** con velocità e ping.
- **Meteo** di qualsiasi città, con l'icona della condizione attuale.
- **Brano in riproduzione** da Spotify, YouTube Music, browser e ogni app che usa i controlli multimediali di Windows.
- **Tema scuro e chiaro**, sfondo con immagine o GIF animata, quattro orientamenti.
- **Italiano e inglese**: segue la lingua di Windows finché non ne scegli una.
- **Leggero**: il pannello si ridisegna solo quando cambia qualcosa (circa 0,7 ms per frame) e non disegna nulla se il pannello è scollegato e la finestra è chiusa.

## Requisiti

| | |
|---|---|
| **Sistema** | Windows 10 o 11, 64 bit |
| **Case** | Mars Gaming MC-3TCORELCD (controller HLVMAX `33C3:F101`). Sono supportati anche i pannelli MacroSilicon MS9132, con `libusb0.dll`. |
| **Temperatura e consumo CPU** | [MSI Afterburner](https://www.msi.com/Landing/afterburner/graphics-cards) aperto, con *CPU temperature* e *CPU power* attivi in *Impostazioni → Monitoraggio*. In alternativa [HWiNFO](https://www.hwinfo.com) con *Shared Memory Support*. |
| **Dati GPU** | Driver NVIDIA (letti tramite NVML). |

## Per iniziare

1. Scarica `MarsDisplay-1.0.0-windows-x64.zip` da [Releases](https://github.com/zChronoX/MarsDisplay/releases/latest) ed estrailo dove vuoi.
2. Avvia `MarsDisplay.exe`. Resta nella tray: clic sinistro sull'icona per anteprima e impostazioni.
3. Imposta la località del meteo e attiva **Avvio → Con Windows**.

Le impostazioni sono salvate in `%APPDATA%\MarsDisplay\config.toml`. Per tenerle accanto all'eseguibile (uso portatile), crea un file `config.toml` vuoto nella stessa cartella.

## Riga di comando

| Comando | Descrizione |
|---|---|
| `MarsDisplay.exe --sensors` | Mostra cosa arriva da Afterburner, HWiNFO e Windows |
| `MarsDisplay.exe --list-devices` | Elenca i controller del pannello collegati |
| `MarsDisplay.exe --snapshot out.png [--theme light] [--lang it]` | Salva il pannello come immagine |
| `MarsDisplay.exe --minimized` | Avvia nella tray |
| `MarsDisplay.exe --help` | Tutte le opzioni |

## Compilare dai sorgenti

```powershell
rustup target add x86_64-pc-windows-gnu
cargo build --release --features gui-subsystem
# target\release\MarsDisplay.exe
```

Senza `--features gui-subsystem` l'eseguibile tiene la finestra della console, utile per il debug. Icona e informazioni di versione vengono incorporate se è disponibile `windres` (MinGW).

## Privacy

MarsDisplay si collega solo a [Open-Meteo](https://open-meteo.com) per il meteo e fa il ping a `1.1.1.1` per la latenza (modificabile con `ping_host` in `config.toml`). Non raccoglie né invia nient'altro.

## Ringraziamenti

- [Google Sans Flex](https://fonts.google.com/specimen/Google+Sans+Flex), SIL Open Font License ([assets/fonts/OFL.txt](assets/fonts/OFL.txt))
- Dati meteo di [Open-Meteo.com](https://open-meteo.com), CC BY 4.0
- Dati dei sensori dalla memoria condivisa di [MSI Afterburner](https://www.msi.com/Landing/afterburner/graphics-cards) e [HWiNFO](https://www.hwinfo.com)

MarsDisplay è un progetto indipendente, non affiliato né approvato da Mars Gaming. Tutti i marchi appartengono ai rispettivi proprietari.

## Licenza

[MIT](LICENSE) © 2026 Giovanni
