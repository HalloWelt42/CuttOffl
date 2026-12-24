<p align="center">
  <img src="docs/logo.png" alt="CuttOffl - Video Studio" width="260">
</p>

# CuttOffl

Video schneiden - lokal, ohne Cloud, ohne Konto.

CuttOffl ist eine Mac-App. Videos ins Fenster ziehen, teilen, kürzen, umstellen, exportieren. Die App schneidet auf das Bild genau, kopiert so viel wie möglich unverändert aus dem Original und rechnet nur die Ränder neu. Zum Verkleinern gibt es sieben Qualitätsstufen und eine Zielgröße in Megabyte, mit erwarteter Größe und Vergleichsbild vor dem Export.
Dazu kommen Musik mit Blenden und Untertitel, als Datei oder fest im Bild. Projekte der früheren Fassung lassen sich
übernehmen. Die Originale bleiben, wo sie sind. Entscheidungen, Aufbau und Etappen stehen in [`docs/PLAN.md`](docs/PLAN.md).

## Bauen

Nötig sind ein Mac mit Apple Silicon ab macOS 13.3, die Xcode-Werkzeuge, Rust, Node, meson, ninja und pkg-config.

```bash
npm --prefix oberflaeche ci
bash tools/installieren.sh
```

Das zweite Skript baut beim ersten Mal auch das beiliegende FFmpeg und legt die App in den Ordner Programme. Ohne eigene
Signatur im Schlüsselbund davor `CUTTOFFL_SIGNATUR=-` setzen.

## Lizenz

Nicht-kommerzielle Lizenz v2.0 (`LicenseRef-CuttOffl-NC-2.0`), basierend auf
[CC BY-NC-ND 4.0](https://creativecommons.org/licenses/by-nc-nd/4.0/legalcode.de)
mit Ergänzungen. Copyright 2026 HalloWelt42. Private Nutzung erlaubt,
kommerzielle Nutzung und Veröffentlichung modifizierter Versionen nicht.
Vollständig in [`LICENSE`](LICENSE).

Die verwendete Drittsoftware steht mit ihren Lizenzen in [`NOTICE.md`](NOTICE.md).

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
