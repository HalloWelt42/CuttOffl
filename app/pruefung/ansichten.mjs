// Zeigt jede Seite in allen Schriftstufen, hell und dunkel, groß und klein, und sucht Abgeschnittenes. Mit einem Ordner
// als Angabe legt sie dort Bilder ab.
//
//   node app/pruefung/ansichten.mjs [Ordner]
import { copyFileSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { App, bis, ordner, warten } from "./stand.mjs";
import { erzeugen, musik } from "./videos.mjs";

const wo = ordner();
const ziel = process.argv[2];
if (ziel) mkdirSync(ziel, { recursive: true });
mkdirSync(join(wo, "videos"));
mkdirSync(join(wo, "daten"));
// Dort antwortet niemand; so ist auch die längste Meldung zu sehen.
writeFileSync(join(wo, "daten/leitstelle.json"), JSON.stringify({ adresse: "http://127.0.0.1:9", modell: "ohr" }));
writeFileSync(join(wo, "daten/leitstelle.schluessel"), "geheim");
writeFileSync(join(wo, "videos/Anreise.srt"), ["Endlich raus aus der Stadt", "Hinten rauscht schon der Bach", "Unsere Hütte, endlich ohne Netz und ohne Termine", "Der erste Kaffee"]
  .map((t, i) => `${i + 1}\n00:00:${String(i * 3 + 1).padStart(2, "0")},000 --> 00:00:${String(i * 3 + 3).padStart(2, "0")},500\n${t}\n`).join("\n"));
const lieder = [musik(join(wo, "videos/Lagerfeuer am See mit sehr langem Namen.m4a"), 14, 330), musik(join(wo, "videos/Wind.wav"), 6, 200)];

function frueheresAnlegen() {
  const alt = join(wo, "alt");
  for (const n of ["db", "originals"]) mkdirSync(join(alt, n), { recursive: true });
  copyFileSync(join(wo, "videos/Anreise.mp4"), join(alt, "originals/ab.mp4"));
  const db = new DatabaseSync(join(alt, "db/cuttoffl.db"));
  db.exec(`CREATE TABLE files (id TEXT, original_name TEXT, stored_name TEXT, path TEXT, video_codec TEXT, transcript_path TEXT);
    CREATE TABLE projects (id TEXT, name TEXT, source_file_id TEXT, edl_json TEXT, updated_at TEXT);
    INSERT INTO files VALUES ('v', 'See.mp4', 'ab.mp4', '/app/data/originals/ab.mp4', 'h264', NULL), ('w', 'Weg.mp4', 'cd.mp4', '/x/cd.mp4', 'h264', NULL)`);
  const eintrag = db.prepare("INSERT INTO projects VALUES (?, ?, ?, ?, ?)");
  const schnitt = JSON.stringify({ timeline: [{ id: "x", src_start: 1, src_end: 4 }] });
  eintrag.run("1", "Urlaub", "v", schnitt, "2026-01-02");
  eintrag.run("2", "Ein Projekt mit einem wirklich sehr langen Namen, der nirgends hineinpasst und kein Ende nimmt", "w", schnitt, "2026-01-01");
  db.close();
  return alt;
}
const filme = [
  erzeugen(join(wo, "videos/Anreise.mp4"), { bilder: 400 }),
  erzeugen(join(wo, "videos/Ein Tag mit sehr langem Dateinamen am See.mp4"), { bilder: 250 }),
];
const alt = frueheresAnlegen();
const app = await new App(wo).starten();

/** Was aus seinem Kasten läuft: Wörter mit Auslassungspunkten dürfen das, alles andere nicht. */
const SUCHE = `(() => {
  const funde = [];
  const name = (e) => e.className?.toString().slice(0, 40) + " " + (e.title || e.textContent).trim().slice(0, 40);
  if (document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight) funde.push("die Seite rollt");
  for (const e of document.querySelectorAll("button, .etikett, .wert, .zaehler, .kennzahl, .option, .einstellung, .eintrag, .pult, .kopf, .tafelkopf, .fuss, .kuerzel div, .schritte li, .wer, .ankreuzen, .untertitelliste, .zeile, .spurkopf > div, .tabs, .schiene, h1, h2")) {
    const s = getComputedStyle(e), r = e.getBoundingClientRect();
    if (!r.width || e.closest(".kurz, .clip, .markiert, .band")) continue;
    if (e.scrollWidth > e.clientWidth + 1 && s.overflow !== "auto" && s.display !== "inline") funde.push("zu breit: " + name(e));
    if (r.right > innerWidth + 1 || r.left < -1) funde.push("aus dem Fenster: " + name(e));
  }
  for (const e of document.querySelectorAll(".blatt h2")) {
    const r = e.getBoundingClientRect();
    if (r.left < 76 && r.top < 38) funde.push("unter den Fensterknöpfen: " + name(e));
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
  untertitel: async () => { await app.klick(".neben .tabs button:last-child"); await app.befehl("springen", { sprung: { art: "zu", zeit: 8_000_000 } }); },
  musik: () => app.js('(() => { const e = document.querySelector(".lied"), r = e.getBoundingClientRect(); return [r.x + 40, r.y + 8]; })()').then(([x, y]) => app.maus({ x, y })),
  clip: () => app.mitte(".clip:nth-child(2) .schild").then((p) => app.maus(p)),
  original: async () => { await seite("Schnitt"); await app.klick(".videoknopf"); },
  export: async () => { await app.klick('[data-tut="original_zu"]'); await app.menue("export"); },
  exportstufe: () => exportart("Qualitätsstufe", 'document.querySelectorAll(".stufe").length > 3'),
  exportziel: () => exportart("Zielgröße", '!!document.querySelector(".zielfeld")'),
  exporte: async () => { await app.klick('.blatt [title="Schließen (Esc)"]'); await seite("Exporte"); },
  einstellungen: () => seite("Einstellungen"),
  frueher: async () => { await app.waehle(alt); await app.menue("altprojekte"); await bis("frühere Projekte", () => app.js('!!document.querySelector(".ankreuzen")')); },
  hilfe: async () => { await app.klick('.blatt [title="Schließen (Esc)"]'); await seite("Hilfe"); },
};
async function exportart(name, da) {
  await app.js(`[...document.querySelectorAll(".blatt button")].find((b) => b.innerText.trim() === "${name}").click(); 1`);
  await bis(`${name} steht da`, () => app.js(`${da} && !document.querySelector(".blatt .fa-spinner")`), 20_000);
}
const einstellen = async (werte) => {
  await app.befehl("einstellungen_setzen", { werte: { thema: "dunkel", schrift: 0, schmal: false, exportordner: null, ...werte } });
  await bis("eingestellt", () => app.js(`document.documentElement.dataset.schrift === "${werte.schrift ?? 0}"`));
};

let funde = 0;
try {
  await app.befehl("videos_aufnehmen", { pfade: filme });
  await bis("zwei Clips", () => app.js('document.querySelectorAll(".clip").length === 2'));
  await app.befehl("springen", { sprung: { art: "zu", zeit: 6_000_000 } });
  await warten(100);
  await app.taste("s");
  await bis("drei Clips", () => app.js('document.querySelectorAll(".clip").length === 3'));
  await app.befehl("springen", { sprung: { art: "zu", zeit: 2_000_000 } });
  await app.befehl("musik_aufnehmen", { pfade: lieder });
  await app.befehl("springen", { sprung: { art: "zu", zeit: 5_000_000 } });
  await app.befehl("musik_aufnehmen", { pfade: [lieder[1]] });
  await bis("drei Stücke Musik", () => app.js('document.querySelectorAll(".lied canvas").length === 3'));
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
