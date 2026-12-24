// Zeigt jede Seite in allen Schriftstufen, hell und dunkel, groß und klein, und sucht Abgeschnittenes. Mit einem Ordner
// als Angabe legt sie dort Bilder ab.
//
//   node app/pruefung/ansichten.mjs [Ordner]
import { mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { App, bis, ordner, warten } from "./stand.mjs";
import { erzeugen } from "./videos.mjs";

const wo = ordner();
const ziel = process.argv[2];
if (ziel) mkdirSync(ziel, { recursive: true });
mkdirSync(join(wo, "videos"));
const app = await new App(wo).starten();

/** Was aus seinem Kasten läuft: Wörter mit Auslassungspunkten dürfen das, alles andere nicht. */
const SUCHE = `(() => {
  const funde = [];
  const name = (e) => e.className?.toString().slice(0, 40) + " " + (e.title || e.textContent).trim().slice(0, 40);
  if (document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight) funde.push("die Seite rollt");
  for (const e of document.querySelectorAll("button, .etikett, .wert, .zaehler, .kennzahl, .option, .einstellung, .eintrag, .pult, .kopf, .tafelkopf, .fuss, .kuerzel div, .schritte li, .schiene, h1, h2")) {
    const s = getComputedStyle(e), r = e.getBoundingClientRect();
    if (!r.width || e.closest(".kurz, .clip, .markiert, .band")) continue;
    if (e.scrollWidth > e.clientWidth + 1 && s.overflow !== "auto" && s.display !== "inline") funde.push("zu breit: " + name(e));
    if (r.right > innerWidth + 1 || r.left < -1) funde.push("aus dem Fenster: " + name(e));
  }
  for (const e of document.querySelectorAll(".seite .video .bild")) if (e.getBoundingClientRect().height < 10) funde.push("Videobild fehlt in der Seitenleiste");
  for (const reihe of document.querySelectorAll(".pult, .kopf, .tafelkopf")) {
    const k = [...reihe.querySelectorAll("button, .zahl, b")].map((e) => [e, e.getBoundingClientRect()]).filter(([, r]) => r.width);
    for (const [e, r] of k) for (const [f, q] of k)
      if (e !== f && !e.contains(f) && !f.contains(e) && r.left < q.left && r.right > q.left + 1 && r.top < q.bottom && q.top < r.bottom) funde.push("überdeckt: " + name(e) + " / " + name(f));
  }
  return [...new Set(funde)];
})()`;

const seite = (name) => app.klick(`.punktzeile[title="${name}"]`);
const SEITEN = {
  projekte: () => seite("Projekte"),
  schnitt: () => seite("Schnitt"),
  original: async () => { await seite("Schnitt"); await app.klick(".videoknopf"); },
  export: async () => { await app.klick('[data-tut="original_zu"]'); await app.menue("export"); },
  exporte: async () => { await app.klick('.blatt [title="Schließen (Esc)"]'); await seite("Exporte"); },
  einstellungen: () => seite("Einstellungen"),
  hilfe: () => seite("Hilfe"),
};
const einstellen = async (werte) => {
  await app.befehl("einstellungen_setzen", { werte: { thema: "dunkel", schrift: 0, schmal: false, exportordner: null, ...werte } });
  await bis("eingestellt", () => app.js(`document.documentElement.dataset.schrift === "${werte.schrift ?? 0}"`));
};

let funde = 0;
try {
  await app.befehl("videos_aufnehmen", { pfade: [
    erzeugen(join(wo, "videos/Anreise.mp4"), { bilder: 400 }),
    erzeugen(join(wo, "videos/Ein Tag mit sehr langem Dateinamen am See.mp4"), { bilder: 250 }),
  ] });
  await bis("zwei Clips", () => app.js('document.querySelectorAll(".clip").length === 2'));
  await app.befehl("springen", { sprung: { art: "zu", zeit: 6_000_000 } });
  await warten(100);
  await app.taste("s");
  await bis("drei Clips", () => app.js('document.querySelectorAll(".clip").length === 3'));
  await app.befehl("exportieren", { name: "Mein Film", ordner: null });
  await bis("exportiert", () => app.js('!!document.querySelector(".fuss [title=\\"Im Finder zeigen\\"]")'));
  for (const [breite, hoehe] of [[1440, 900], [1080, 680]])
    for (const [thema, schrift, schmal] of [["dunkel", 0, false], ["hell", 1, false], ["dunkel", 2, false], ["hell", 2, true]]) {
      await app.fragen({ art: "groesse", breite, hoehe });
      await einstellen({ thema, schrift, schmal });
      for (const [name, zeigen] of Object.entries(SEITEN)) {
        await zeigen();
        await warten(170);
        const gefunden = await app.js(SUCHE);
        const was = `${name}-${breite}-${thema}-${schrift}${schmal ? "-schmal" : ""}`;
        if (gefunden.length) console.log(`${was}\n  ${gefunden.join("\n  ")}`);
        funde += gefunden.length;
        if (ziel) await app.bild(join(ziel, `${was}.png`));
      }
    }
  console.log(funde ? `${funde} Funde` : "Nichts abgeschnitten");
} finally {
  await app.beenden();
  if (app.ausgabe) console.log(app.ausgabe);
  rmSync(wo, { recursive: true });
}
process.exit(funde ? 1 : 0);
