# Changelog

## 1.0.0 · 2026-12-13

First public release.

- New panel layout: CPU and GPU gauges, motherboard block, memory, disk, network, weather and now playing.
- Dark and light themes for the panel and the settings window.
- English and Italian; the language follows Windows until one is chosen.
- Hardware detected automatically: CPU model and cores, motherboard and chipset, RAM type and real speed, GPU clocks and PCIe bus.
- CPU temperature and power from MSI Afterburner, with HWiNFO as a fallback; no admin rights or drivers needed.
- The panel is redrawn only when something changes, and nothing is drawn while it is unplugged and the window is closed.
- Command-line tools (`--sensors`, `--list-devices`, `--snapshot`) now print to the terminal from the release build too.
