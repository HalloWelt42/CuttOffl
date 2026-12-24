// Was rund um den Schnitt passiert: Lautstärke, Ablegen, Entfernen, Menü, Einstellungen und hartes Beenden.
//
//   cargo build -p cuttoffl-app --features pruefstand && node app/pruefung/rundherum.mjs
import assert from "node:assert/strict";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { App, bis, ordner, warten } from "./stand.mjs";
import { erzeugen, pegel } from "./videos.mjs";

const wo = ordner();
mkdirSync(join(wo, "videos"));
const a = erzeugen(join(wo, "videos/a.mp4"), { bilder: 250 });
const b = erzeugen(join(wo, "videos/b.mp4"), { bilder: 100 });
let app = await new App(wo).starten();

const projekte = () => readdirSync(join(wo, "daten/projekte")).filter((n) => n.endsWith(".json"));
const lies = (id) => JSON.parse(readFileSync(join(wo, "daten/projekte", id), "utf8"));
const clips = (n) => bis(`${n} Clips`, () => app.js(`document.querySelectorAll(".clip").length === ${n}`));
const seite = (name) => app.klick(`.punktzeile[title="${name}"]`);
const ablegen = (pfade) =>
  app.js(`window.__TAURI_INTERNALS__.invoke("plugin:event|emit_to", { target: { kind: "Webview", label: "haupt" }, event: "tauri://drag-drop", payload: { paths: ${JSON.stringify(pfade)}, position: { x: 400, y: 300 } } }).catch((f) => (window.__abgelehnt ??= []).push("ablegen: " + f)); 1`);
const druecken = (art) =>
  app.js(`document.querySelector(".halten").dispatchEvent(new PointerEvent("${art}", { bubbles: true })); 1`);

const pruefungen = {
  async "Abgelegte Videos: neues Projekt, im Schnitt in die Liste, mit Plus in den Film"() {
    await ablegen([a]);
    await clips(1);
    await ablegen([b]);
    await bis("in der Liste gelesen", () => app.js('document.querySelectorAll(".video").length === 2 && !!document.querySelectorAll(".video")[1].querySelector(".ohne:not(:disabled)")'));
    assert.equal(await app.js('document.querySelectorAll(".clip").length'), 1, "in den Schnitt kommt es erst auf Wunsch");
    await warten(300);
    await app.js('document.querySelectorAll(".video")[1].querySelector(".ohne").click(); 1');
    await clips(2);
    await bis("gesichert", () => projekte().length === 1 && lies(projekte()[0]).clips?.length === 2);
  },
  async "Lautstärke wirkt im Export"() {
    await app.js(`(() => { const s = document.querySelector('.neben input[type="range"]'); return s && [s.min, s.max, s.value]; })()`);
    const ids = lies(projekte()[0]).clips.map((c) => c.id);
    await app.befehl("clip_lautstaerke", { id: ids[0], prozent: 50, zug: "p" });
    await app.befehl("clip_lautstaerke", { id: ids[1], prozent: 0, zug: "q" });
    await warten(700);
    await app.befehl("exportieren", { name: "Leise", ordner: null });
    const datei = join(wo, "filme/Leise.mp4");
    await bis("exportiert", () => existsSync(datei) && app.js('!!document.querySelector(".fuss [title=\\"Im Finder zeigen\\"]")'));
    const voll = pegel(a, 1, 8);
    const halb = pegel(datei, 1, 8);
    const stumm = pegel(datei, 10.5, 3);
    assert.ok(Math.abs(voll - halb - 6) < 0.6, `halb so laut sind 6 dB weniger: ${voll} und ${halb}`);
    assert.ok(stumm < -80, `stumm: ${stumm}`);
  },
  async "Menü sperrt, was nicht geht, und setzt Einstellungen"() {
    await app.menue("thema_hell");
    await bis("hell", () => app.js('document.documentElement.dataset.look === "hifi-hell"'));
    await app.menue("schrift_groesser");
    await app.menue("schrift_groesser");
    await app.menue("schrift_groesser");
    await bis("sehr groß, nicht weiter", () => app.js('document.documentElement.dataset.schrift === "2"'));
    await seite("Hilfe");
    await app.menue("teilen");
    await warten(200);
    assert.equal(lies(projekte()[0]).clips.length, 2, "auf einer anderen Seite wirkt Teilen nicht");
  },
  async "Hart beendet: Schnitt und Einstellungen sind noch da"() {
    await warten(700);
    await app.aus();
    app = await new App(wo).starten();
    assert.equal(await app.js("document.documentElement.dataset.schrift"), "2");
    await bis("Projekt in der Liste", () => app.js('document.querySelectorAll(".projekt").length === 1'));
    await app.klick(".projekt .oeffnen");
    await clips(2);
  },
  async "Entfernen braucht eine Sekunde Halten, Videos bleiben"() {
    const [datei] = projekte();
    await seite("Projekte");
    await bis("Projekte", () => app.js('!!document.querySelector("[title=\\"Projekt entfernen\\"]")'));
    await app.klick('[title="Projekt entfernen"]');
    await bis("Folgen stehen da", () => app.text(".folge").then((t) => t?.includes("Papierkorb")));
    await druecken("pointerdown");
    await warten(500);
    await druecken("pointerup");
    await warten(800);
    assert.deepEqual(projekte(), [datei], "kurzes Drücken entfernt nichts");
    await druecken("pointerdown");
    await bis("weg", () => projekte().length === 0);
    await bis("Liste leer", () => app.js('document.querySelectorAll(".projekt").length === 0'));
    assert.ok(existsSync(a) && existsSync(b));
    // Nur die eigene Projektdatei dieser Prüfung, sie heißt nach ihrer einmaligen Kennung.
    try { rmSync(join(homedir(), ".Trash", datei)); } catch { console.log(`          im Papierkorb geblieben: ${datei}`); }
  },
};

let schlecht = 0;
try {
  for (const [name, pruefen] of Object.entries(pruefungen)) {
    const start = performance.now();
    try {
      await pruefen();
      console.log(`gut       ${name} (${Math.round(performance.now() - start)} ms)`);
    } catch (f) {
      schlecht += 1;
      console.log(`SCHLECHT  ${name}\n${f.message}`, await app.abgelehnt());
      break;
    }
  }
} finally {
  await app.beenden();
  if (app.ausgabe) console.log(app.ausgabe);
  if (schlecht) console.log(`Liegt noch da: ${wo}`);
  else rmSync(wo, { recursive: true });
}
process.exit(schlecht ? 1 : 0);
