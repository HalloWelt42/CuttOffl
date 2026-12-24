// Startet die echte Mac-App mit Prüfstand (app/src-tauri/src/pruefstand.rs) und bedient sie. Sie bekommt einen eigenen
// Datenordner nur für diese Prüfung; Projekte und Exporte des Nutzers bleiben unberührt.
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, realpathSync } from "node:fs";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

const PROGRAMM = process.env.CUTTOFFL_APP ?? join(import.meta.dirname, "../../target/debug/cuttoffl-app");
const FRIST_MS = 6_000;

export const warten = (ms) => new Promise((weiter) => setTimeout(weiter, ms));

/** Wartet, bis `pruefen` etwas Wahres liefert, und gibt es zurück. */
export async function bis(was, pruefen, frist = FRIST_MS) {
  const ende = performance.now() + frist;
  let zuletzt;
  while (performance.now() < ende) {
    zuletzt = await pruefen();
    if (zuletzt) return zuletzt;
    await warten(30);
  }
  throw new Error(`Nach ${frist} ms nicht eingetreten: ${was}`);
}

/** Ein Ordner nur für diese Prüfung, ohne symbolische Verknüpfung im Weg. Ein Socket verträgt höchstens 104 Zeichen. */
export const ordner = () => realpathSync(mkdtempSync(join(tmpdir(), "cuttoffl-")));

export class App {
  constructor(wo) {
    this.wo = wo;
    this.weg = join(wo, "s");
  }

  async starten() {
    const env = { ...process.env, CUTTOFFL_PRUEFSTAND: this.weg, CUTTOFFL_DATEN: this.wo };
    this.ausgabe = "";
    this.prozess = spawn(PROGRAMM, [], { env, stdio: ["ignore", "pipe", "pipe"] });
    for (const strom of [this.prozess.stdout, this.prozess.stderr]) strom.on("data", (d) => (this.ausgabe += d));
    this.zuEnde = new Promise((fertig) => this.prozess.on("exit", (code, signal) => fertig({ code, signal })));
    try {
      await bis("die App steht", () => this.js('!!document.querySelector(".start,.buehne")').catch(() => false));
    } catch (f) {
      await this.aus();
      throw new Error(`${f.message}\n${this.ausgabe}`);
    }
    return this;
  }

  /** Beendet die App und wartet, bis sie weg ist. */
  async beenden() {
    await this.fragen({ art: "beenden" }).catch(() => {});
    return Promise.race([this.zuEnde, warten(FRIST_MS).then(() => "läuft noch")]);
  }

  async aus() {
    this.prozess?.kill("SIGKILL");
    await this.zuEnde;
  }

  fragen(auftrag) {
    return new Promise((fertig, fehler) => {
      const verbindung = connect(this.weg);
      let text = "";
      verbindung.on("error", fehler);
      verbindung.on("connect", () => verbindung.write(`${JSON.stringify(auftrag)}\n`));
      verbindung.on("data", (d) => (text += d));
      verbindung.on("end", () => {
        const antwort = text ? JSON.parse(text) : null;
        if (antwort?.fehler) fehler(new Error(`${antwort.fehler}: ${JSON.stringify(auftrag)}`));
        else fertig(antwort);
      });
    });
  }

  js = (text) => this.fragen({ art: "js", text });
  menue = (kennung) => this.fragen({ art: "menue", kennung });
  /** Womit der nächste Dialog zum Wählen antwortet */
  waehle = (...pfade) => this.fragen({ art: "waehle", pfade });
  /** Der Ton der Vorschau als Datei */
  tonprobe = (ziel) => this.fragen({ art: "tonprobe", ziel }).then(() => ziel);
  player = () => this.fragen({ art: "player" });
  /** Ruft einen Befehl der Hülle, so wie es die Oberfläche tut, ohne auf das Ergebnis zu warten. */
  befehl = (name, werte = {}) =>
    this.js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)}, ${JSON.stringify(werte)}).catch((f) => (window.__abgelehnt ??= []).push(${JSON.stringify(name)} + ": " + f)); 1`);
  /** Was die Hülle seit dem letzten Mal abgelehnt hat, und was als Meldung im Fenster steht. */
  abgelehnt = () => this.js('[...(window.__abgelehnt?.splice(0) ?? []), ...[...document.querySelectorAll(".meldung")].map((m) => m.innerText)]');
  text = (wahl) => this.js(`document.querySelector(${JSON.stringify(wahl)})?.textContent?.trim() ?? null`);
  klick = (wahl) => this.js(`document.querySelector(${JSON.stringify(wahl)})?.click(); 1`);
  taste = (key, mehr = {}) =>
    this.js(`window.dispatchEvent(new KeyboardEvent("keydown", ${JSON.stringify({ key, ...mehr, cancelable: true })})); 1`);

  /** Drückt oder lässt los, sobald die echte Maustaste frei ist. */
  griff = (griff, p) => bis("die Maustaste ist frei", async () => !(await this.fragen({ art: "maus", griff, ...p }))?.belegt, 30_000);

  /** Zieht mit der Maus von einer Stelle zur anderen; ohne Ziel ist es ein Klick. */
  async maus(von, nach = von, schritte = 8) {
    await this.griff("druecken", von);
    for (let i = 1; i <= schritte && nach !== von; i += 1) {
      const p = i / schritte;
      await this.fragen({ art: "maus", griff: "ziehen", x: von.x + (nach.x - von.x) * p, y: von.y + (nach.y - von.y) * p });
      await warten(16);
    }
    await this.griff("loslassen", nach);
  }

  /** Die Mitte eines Elements, auf Wunsch versetzt. */
  async mitte(wahl, dx = 0, dy = 0) {
    const r = await this.js(`(() => { const r = document.querySelector(${JSON.stringify(wahl)}).getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })()`);
    return { x: r[0] + r[2] / 2 + dx, y: r[1] + r[3] / 2 + dy };
  }

  /** Wartet, bis der Player nichts mehr lädt und nirgends hinspringt. */
  async ruhig() {
    await warten(60);
    return bis("der Player ist ruhig", async () => {
      const p = await this.player();
      return p?.ruhig && p;
    });
  }

  /** Ein Bild des Fensters, wie es auf dem Schirm steht. */
  async bild(datei) {
    const { nummer } = await this.fragen({ art: "fenster" });
    execFileSync("screencapture", ["-x", "-o", `-l${nummer}`, datei]);
    return datei;
  }
}
