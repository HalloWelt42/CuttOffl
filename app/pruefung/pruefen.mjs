// Bedient die gebaute App wie ein Nutzer und liest nach, was dabei herauskommt.
//
//   cargo build -p cuttoffl-app --features pruefstand && node app/pruefung/pruefen.mjs [Teil des Namens]
import assert from "node:assert/strict";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { App, bis, ordner, warten } from "./stand.mjs";
import { eigenschaften, erzeugen, nummerImFenster, nummern } from "./videos.mjs";

const wo = ordner();
const app = new App(wo);
const videos = join(wo, "videos");
mkdirSync(videos);
const VP9 = ["-c:v", "libvpx-vp9", "-g", "50", "-b:v", "2M", "-cpu-used", "8"];
const a = erzeugen(join(videos, "a.mp4"), { bilder: 250 });
const b = erzeugen(join(videos, "b.mov"), { bilder: 90, rate: 30, groesse: "640x480" });
const c = erzeugen(join(videos, "c.webm"), { bilder: 100, kodierer: VP9, ton: ["-c:a", "libopus"] });

const projekt = () => app.js("window.__pruef.projekt");
const lage = () => app.js("window.__pruef.lage");
const clips = async () => (await projekt()).clips.map((k) => [k.von / 40_000, k.bis / 40_000]);
const rahmen = () => app.js(`(() => { const r = document.querySelector(".schau").getBoundingClientRect(); return { x: r.x, y: r.y, breite: r.width, hoehe: r.height }; })()`);

async function zuSehen() {
  await app.ruhig();
  // Der Player ist fertig, der Bildschirm braucht noch einen Augenblick.
  await warten(120);
  const datei = await app.bild(join(wo, "schirm.png"));
  return nummerImFenster(datei, await rahmen(), await app.js("innerWidth"));
}
const springe = async (bild) => {
  await app.befehl("springen", { sprung: { art: "zu", zeit: bild * 40_000 } });
  await bis(`Bild ${bild}`, async () => (await lage()).zeit === bild * 40_000);
};
const taste = async (key, mehr) => (await app.taste(key, mehr), warten(80));
/** Nach einer Änderung wartet das nächste Lesen, bis sie angekommen ist. */
const clipsWerden = (soll) =>
  bis(`Clips ${JSON.stringify(soll)}`, async () => JSON.stringify(await clips()) === JSON.stringify(soll)).catch(async (f) => {
    throw new Error(`${f.message}, sind ${JSON.stringify(await clips())}`);
  });

/** Fängt die Ereignisse der Hülle mit, damit die Prüfung ihren Stand kennt. */
async function mithoeren() {
  await app.js(`(async () => {
    const i = window.__TAURI_INTERNALS__;
    window.__pruef ??= {};
    for (const name of ["projekt", "lage", "exporte"])
      await i.invoke("plugin:event|listen", { event: name, target: { kind: "Any" }, handler: i.transformCallback((e) => (window.__pruef[name] = e.payload)) });
    window.__pruef.bereit = 1;
  })(); 1`);
  await bis("die Prüfung hört mit", () => app.js("window.__pruef.bereit"));
}

const pruefungen = {
  async "Video öffnen: ganzes Video steht im Schnitt, Bild sitzt im Fenster"() {
    await app.befehl("videos_aufnehmen", { pfade: [a] });
    await bis("ein Clip", async () => (await projekt())?.clips.length === 1);
    assert.deepEqual(await clips(), [[0, 250]]);
    assert.equal(await zuSehen(), 0);
    const [r, p] = [await rahmen(), await app.player()];
    const hoehe = await app.js("innerHeight");
    assert.ok(Math.abs(r.x - p.rahmen[0]) < 0.6 && Math.abs(hoehe - r.y - r.hoehe - p.rahmen[1]) < 0.6, "Loch und Bild decken sich");
  },
  async "Springen zeigt genau das verlangte Bild"() {
    for (const bild of [1, 49, 50, 51, 133, 249]) {
      await springe(bild);
      assert.equal(await zuSehen(), bild);
    }
    await taste("ArrowLeft");
    assert.equal(await zuSehen(), 248);
    await taste("ArrowLeft", { shiftKey: true });
    assert.equal(await zuSehen(), 238);
  },
  async "Teilen, entfernen, widerrufen"() {
    await springe(100);
    await taste("s");
    await clipsWerden([[0, 100], [100, 250]]);
    await springe(150);
    await taste("s");
    await clipsWerden([[0, 100], [100, 150], [150, 250]]);
    await app.maus(await app.mitte(".clip:nth-child(2) .schild"));
    await bis("Clip 2 gewählt", () => app.js('document.querySelector(".clip:nth-child(2)").classList.contains("gewaehlt")'));
    await taste("Backspace");
    await clipsWerden([[0, 100], [150, 250]]);
    await springe(100);
    assert.equal(await zuSehen(), 150, "nach dem Schnitt kommt das spätere Bild");
    await taste("ArrowLeft");
    assert.equal(await zuSehen(), 99);
    await app.menue("zurueck");
    await clipsWerden([[0, 100], [100, 150], [150, 250]]);
    await app.menue("vor");
    await clipsWerden([[0, 100], [150, 250]]);
  },
  async "Ziehen am Rand kürzt und ist ein Schritt beim Widerrufen"() {
    const griff = await app.mitte(".clip:nth-child(1) .griff.r");
    const breite = await app.js('document.querySelector(".clip:nth-child(1)").getBoundingClientRect().width + 3');
    await app.maus(griff, { x: griff.x - breite * 0.3, y: griff.y });
    await bis("gekürzt", async () => Math.abs((await clips())[0][1] - 70) <= 1);
    const ende = (await clips())[0][1];
    assert.equal(await zuSehen(), ende - 1, "beim Ziehen steht das letzte Bild des Clips da");
    await app.menue("zurueck");
    await clipsWerden([[0, 100], [150, 250]]);
  },
  async "Bild für Bild kürzen"() {
    await app.maus(await app.mitte(".clip:nth-child(1) .schild"));
    await bis("Clip 1 gewählt", () => app.text(".neben .wer").then((t) => t.includes("Clip 1")));
    await app.klick('[title="Ende ein Bild früher"]');
    await clipsWerden([[0, 99], [150, 250]]);
    await app.klick('[title="Anfang ein Bild später"]');
    await clipsWerden([[1, 99], [150, 250]]);
    await app.klick('[title="Ende ein Bild später"]');
    await app.klick('[title="Anfang ein Bild früher"]');
    await clipsWerden([[0, 100], [150, 250]]);
  },
  async "Verschieben mit der Maus"() {
    const von = await app.mitte(".clip:nth-child(1) .schild");
    const nach = await app.mitte(".clip:nth-child(2) .griff.r");
    await app.maus(von, { x: nach.x, y: von.y });
    await clipsWerden([[150, 250], [0, 100]]);
    await springe(99);
    assert.equal(await zuSehen(), 249);
    await app.menue("zurueck");
    await clipsWerden([[0, 100], [150, 250]]);
  },
  async "Stelle im Original aussuchen und übernehmen"() {
    await app.klick(".videoknopf");
    await bis("das Original ist offen", async () => (await lage()).original !== null);
    await springe(110);
    assert.equal(await zuSehen(), 110);
    await taste("i");
    await springe(120);
    await taste("o");
    await taste("Enter");
    await bis("drei Clips", async () => (await clips()).length === 3);
    assert.deepEqual((await clips()).find(([von]) => von === 110), [110, 120]);
    await taste("Escape");
    await bis("wieder der Film", async () => (await lage()).original === null);
    await app.menue("zurueck");
    await clipsWerden([[0, 100], [150, 250]]);
  },
  async "Abspielen läuft über den Schnitt bis zum Ende und dann von vorn"() {
    await springe(75);
    await taste(" ");
    const start = performance.now();
    await bis("läuft", async () => (await lage()).laeuft);
    await bis("ist durch", async () => !(await lage()).laeuft);
    const dauer = (performance.now() - start) / 1000;
    assert.ok(Math.abs(dauer - 5) < 0.8, `125 Bilder dauern 5 s, waren ${dauer.toFixed(2)}`);
    assert.equal(await zuSehen(), 249);
    await taste(" ");
    await bis("fängt vorn an", async () => { const l = await lage(); return l.laeuft && l.zeit < 1_500_000; });
    await taste(" ");
    await bis("hält", async () => !(await lage()).laeuft);
    const l = await lage();
    assert.equal(await zuSehen(), l.zeit / 40_000, "Anzeige und Bild stehen auf derselben Stelle");
  },
  async "Export wie Original: bildgenau, überwiegend kopiert"() {
    await app.menue("export");
    await bis("Exportfenster", () => app.js('!!document.querySelector(".blatt")'));
    await app.js(`(() => { const e = document.querySelector(".blatt [aria-label=Name]"); e.value = "Fertig"; e.dispatchEvent(new Event("input", { bubbles: true })); })(); 1`);
    await app.klick(".blatt footer .haupt");
    const datei = join(wo, "filme/Fertig.mp4");
    await bis("fertig", async () => (await app.js("window.__pruef.exporte?.fertig.length")) === 1, 30_000);
    assert.ok(existsSync(datei));
    const soll = [...Array(100).keys(), ...Array.from({ length: 100 }, (_, i) => i + 150)];
    assert.deepEqual(nummern(datei), soll);
    assert.ok((await projekt()).plan.kopiert > 0.7);
    assert.ok(eigenschaften(datei).streams.some((s) => s.codec_type === "audio"));
  },
  async "Export abbrechen lässt nichts liegen"() {
    await app.befehl("ausgabe_setzen", { ausgabe: { ...(await projekt()).ausgabe, video: "hevc", qualitaet: { guete: 75 } } });
    await bis("alles neu", async () => (await projekt()).plan.kopiert === 0);
    await app.befehl("exportieren", { name: "Abbruch", ordner: null });
    await bis("läuft", () => app.js('window.__pruef.exporte.auftraege.some((a) => a.stand.art === "laeuft")'));
    const id = await app.js("window.__pruef.exporte.auftraege[0].id");
    await app.befehl("export_abbrechen", { id });
    await bis("weg", async () => (await app.js("window.__pruef.exporte.auftraege.length")) === 0);
    assert.deepEqual(readdirSync(join(wo, "filme")), ["Fertig.mp4"]);
    await app.befehl("ausgabe_setzen", { ausgabe: { ...(await projekt()).ausgabe, video: "wie_quelle" } });
  },
  async "Anderes Format bekommt eine Vorschaukopie, Größe wird eingepasst"() {
    await app.befehl("videos_aufnehmen", { pfade: [b, c] });
    const fertig = (v) => v.stand.art === "bereit" && v.stand.kopie === null;
    await bis("gelesen und kopiert", async () => { const { videos } = await projekt(); return videos.length === 3 && videos.every(fertig); }, 30_000);
    const vc = (await projekt()).videos.find((v) => v.name === "c.webm");
    await app.befehl("clip_einfuegen", { video: vc.id, stelle: [400_000, 800_000], nach: null });
    await bis("drei Clips", async () => (await clips()).length === 3);
    await springe(203);
    assert.equal(await zuSehen(), 13);
    await app.menue("zurueck");
    await clipsWerden([[0, 100], [150, 250]]);
  },
  async "Projekt schließen und wieder öffnen"() {
    const { id } = await projekt();
    await app.befehl("projekt_umbenennen", { id, name: "Mein Film" });
    await bis("umbenannt", async () => (await projekt()).name === "Mein Film");
    await app.befehl("projekt_neu", { name: "Zweites" });
    await bis("zweites offen", async () => (await projekt()).name === "Zweites");
    const datei = JSON.parse(readFileSync(join(wo, `daten/projekte/${id}.json`), "utf8"));
    assert.equal(datei.name, "Mein Film");
    renameSync(b, `${b}.weg`);
    await app.befehl("projekt_oeffnen", { id });
    await bis("offen, eines fehlt", async () => (await projekt()).id === id && (await projekt()).videos.some((v) => v.stand.art === "fehlt"));
    await clipsWerden([[0, 100], [150, 250]]);
    const fehlt = (await projekt()).videos.find((v) => v.stand.art === "fehlt");
    await app.befehl("video_zuordnen", { id: fehlt.id, pfad: `${b}.weg` });
    await bis("wieder da", async () => (await projekt()).videos.every((v) => v.stand.art === "bereit"));
    renameSync(`${b}.weg`, b);
  },
  async "Was kein Video ist, wird gemeldet und nicht aufgenommen"() {
    const vorher = (await projekt()).videos.length;
    await app.befehl("videos_aufnehmen", { pfade: [join(wo, "daten/einstellungen.json"), import.meta.filename] });
    await bis("Meldung", () => app.js('document.querySelectorAll(".meldung").length > 0'));
    await bis("nicht in der Liste", async () => (await projekt()).videos.length <= vorher + 1);
  },
};

await app.starten();
await mithoeren();
let schlecht = 0;
try {
  for (const [name, pruefen] of Object.entries(pruefungen)) {
    if (process.argv[2] && !name.includes(process.argv[2])) continue;
    const start = performance.now();
    try {
      await pruefen();
      console.log(`gut       ${name} (${Math.round(performance.now() - start)} ms)`);
    } catch (f) {
      schlecht += 1;
      console.log(`SCHLECHT  ${name}\n${f.message}`, await app.abgelehnt(), await app.player(), await lage());
      // Die Prüfungen bauen aufeinander auf.
      break;
    }
  }
} finally {
  await app.beenden();
  if (app.ausgabe) console.log(app.ausgabe);
  // Nach einem Fehler bleibt alles liegen, auch das letzte Bild des Fensters (schirm.png).
  if (schlecht) console.log(`Liegt noch da: ${wo}`);
  else rmSync(wo, { recursive: true });
}
process.exit(schlecht ? 1 : 0);
