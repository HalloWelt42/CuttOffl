<p align="center">
  <img src="docs/logo.png" alt="CuttOffl - Video Studio" width="260">
</p>

# CuttOffl

Video schneiden - lokal, ohne Cloud, ohne Konto.

Dieser Zweig enthält den Neubau als Mac-App. Fertig ist der Kern: Er schneidet auf das Bild genau, kopiert dabei so viel
wie möglich unverändert aus dem Original und rechnet nur die Ränder neu. Entscheidungen, Aufbau und Etappen stehen in
[`docs/PLAN.md`](docs/PLAN.md).

## Ausprobieren

Nötig sind Rust und FFmpeg. Beispiel: zwei Stellen aus einem Video in eine neue Datei, Zeiten in Sekunden.

```bash
cargo run --release --example schneiden -- ziel.mp4 urlaub.mov 12.5 20 urlaub.mov 31 40.2
```

## Lizenz

Nicht-kommerzielle Lizenz v2.0 (`LicenseRef-CuttOffl-NC-2.0`), basierend auf
[CC BY-NC-ND 4.0](https://creativecommons.org/licenses/by-nc-nd/4.0/legalcode.de)
mit Ergänzungen. Copyright 2026 HalloWelt42. Private Nutzung erlaubt,
kommerzielle Nutzung und Veröffentlichung modifizierter Versionen nicht.
Vollständig in [`LICENSE`](LICENSE) und in der App unter **Über**.

Die verwendete Drittsoftware (alles MIT / Apache / BSD / OFL / LGPL)
und die Lizenzen der optionalen Whisper-Modelle stehen in
[`NOTICE.md`](NOTICE.md). Alle Lizenzen sind mit der NC-Lizenz unseres
Projekts kompatibel.

## Unterstützung

Wenn es nützlich ist und du die Weiterentwicklung unterstützen möchtest -
rein freiwillig:

<p>
  <a href="https://ko-fi.com/HalloWelt42">
    <img src="https://ko-fi.com/img/githubbutton_sm.svg" alt="Ko-fi">
  </a>
</p>

<p>
  <img src="https://img.shields.io/badge/Bitcoin-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Bitcoin">
  <code>bc1qnd599khdkv3v3npmj9ufxzf6h4fzanny2acwqr</code>
</p>
<p>
  <img src="https://img.shields.io/badge/Dogecoin-C2A633?style=for-the-badge&logo=dogecoin&logoColor=white" alt="Dogecoin">
  <code>DL7tuiYCqm3xQjMDXChdxeQxqUGMACn1ZV</code>
</p>
<p>
  <img src="https://img.shields.io/badge/Ethereum-3C3C3D?style=for-the-badge&logo=ethereum&logoColor=white" alt="Ethereum">
  <code>0x8A28fc47bFFFA03C8f685fa0836E2dBe1CA14F27</code>
</p>
