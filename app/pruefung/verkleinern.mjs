// Verkleinert ein Video im Exportfenster der echten App: Stufen mit Größe, Zielgröße, Bildrate, Mono, Probe im Vergleich.
//
//   cargo build -p cuttoffl-app --features pruefstand && node app/pruefung/verkleinern.mjs [Ordner für Bilder]
import assert from "node:assert/strict";
import { mkdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { App, bis, ordner, warten } from "./stand.mjs";
import { eigenschaften, erzeugen, nummern } from "./videos.mjs";

const wo = ordner();
const bilder = process.argv[2];
if (bilder) mkdirSync(bilder, { recursive: true });
mkdirSync(join(wo, "videos"));
// 20 s Full HD mit 50 Bildern je Sekunde
const a = erzeugen(join(wo, "videos/Ausflug.mp4"), { bilder: 1000, rate: 50, groesse: "1920x1080" });
const app = await new App(wo).starten();
const js = app.js;
const MB = 1_000_000;

await js(`(async () => {
  const i = window.__TAURI_INTERNALS__;
  window.__pruef = {};
  for (const name of ["projekt", "exporte"])
    await i.invoke("plugin:event|listen", { event: name, target: { kind: "Any" }, handler: i.transformCallback((e) => (window.__pruef[name] = e.payload)) });
})(); 1`);
const ausgabe = () => js("window.__pruef.projekt.ausgabe");
const taste = (text) => js(`[...document.querySelectorAll(".blatt button")].find((b) => b.innerText.trim() === ${JSON.stringify(text)})?.click(); 1`);
const inReihe = (reihe, text) =>
  js(`(() => { const r = [...document.querySelectorAll(".blatt .option")].find((o) => o.firstElementChild.innerText === ${JSON.stringify(reihe)}); [...r.querySelectorAll("button")].find((b) => b.innerText.trim() === ${JSON.stringify(text)}).click(); })(); 1`);
const gewaehlt = (reihe) =>
  js(`[...document.querySelectorAll(".blatt .option")].find((o) => o.firstElementChild.innerText === ${JSON.stringify(reihe)}).querySelector("[aria-pressed=true]")?.innerText.trim() ?? null`);
/** Kennzahlen des Fensters nach ihrem Namen; `fertig` sagt, ob sie zu den Einstellungen passen */
const zahlen = () => js(`Object.fromEntries([...document.querySelectorAll(".blatt .kennzahl")].map((k) => [k.querySelector(".etikett").textContent, { wert: k.querySelector("b").innerText, geschaetzt: k.querySelector("b").classList.contains("geschaetzt") }]))`);
const alsBytes = (text) => {
  const [zahl, einheit] = text.split(/\s/);
  return Number(zahl.replace(",", ".")) * { KB: 1e3, MB: 1e6, GB: 1e9 }[einheit];
};
/** Die Größe unter diesem Namen; der sagt, ob sie geschätzt oder gerechnet ist */
const groesse = async (name) => {
  await warten(300);
  return alsBytes((await bis(name, async () => { const k = (await zahlen())[name]; return k && k.wert !== "-" && k; }, 20_000)).wert);
};
const vorschauTaste = () => js('document.querySelector(".vergleich .taste")?.innerText.trim() ?? null');
/** Bestätigt die Einstellungen und wartet, bis Bild und Größe gerechnet sind. */
async function rechnen() {
  await bis("Vorschau lässt sich rechnen", () => js('!!document.querySelector(".vergleich .taste:not(:disabled)")'));
  await app.klick(".vergleich .taste");
  await bis("die Vorschau ist gerechnet", () => js('!!document.querySelector(".vergleich .neu") && !document.querySelector(".vergleich .taste")'), 30_000);
  await bis("die Größe ist gerechnet", async () => !Object.values(await zahlen()).some((k) => k.geschaetzt));
}
const flaeche = () => js('document.querySelector(".flaeche").getBoundingClientRect().height + document.querySelector(".blatt").getBoundingClientRect().height');
const bild = async (name) => bilder && (await warten(250), await app.bild(join(bilder, `${name}.png`)));
async function exportieren(name) {
  await js(`(() => { const e = document.querySelector(".blatt [aria-label=Name]"); e.value = ${JSON.stringify(name)}; e.dispatchEvent(new Event("input", { bubbles: true })); })(); 1`);
  await app.klick(".blatt footer .haupt");
  const datei = join(wo, `filme/${name}.mp4`);
  await bis(`${name} ist fertig`, () => js(`window.__pruef.exporte?.fertig.some((e) => e.datei.endsWith(${JSON.stringify(`${name}.mp4`)}))`), 60_000);
  await app.menue("export");
  await bis("das Fenster ist wieder da", () => js('!!document.querySelector(".blatt")'));
  return { groesse: statSync(datei).size, nummern: nummern(datei), ...eigenschaften(datei) };
}

let hoehe;
const pruefungen = {
  async "Wie Original: Größe steht gleich da"() {
    await app.befehl("videos_aufnehmen", { pfade: [a] });
    await bis("ein Clip", async () => (await js("window.__pruef.projekt"))?.clips.length === 1);
    await app.menue("export");
    await bis("Exportfenster", () => js('!!document.querySelector(".blatt")'));
    const etwa = await groesse("Größe etwa");
    assert.ok(Math.abs(etwa / statSync(a).size - 1) < 0.1, `${etwa} statt ${statSync(a).size}`);
    assert.equal(await js('!!document.querySelector(".vergleich .neu")'), false, "ohne Bestätigung wird nichts gerechnet");
    await rechnen();
    hoehe = await flaeche();
    await bild("original");
  },
  async "Stufen: jede mit Größe, von oben nach unten kleiner"() {
    await taste("Qualitätsstufe");
    await bis("alle Größen", () => js('document.querySelectorAll(".stufe").length === 7 && !document.querySelector(".stufe .fa-spinner")'), 60_000);
    const groessen = (await js('[...document.querySelectorAll(".stufe .rechtsbuendig")].map((e) => e.innerText)')).map(alsBytes);
    assert.ok(groessen.every((g, i) => i === 0 || g < groessen[i - 1]), groessen.join(" "));
    assert.equal(await gewaehlt("Auflösung"), "720p");
    assert.equal(await gewaehlt("Bilder/s"), "25");
    assert.equal(await flaeche(), hoehe, "das Fenster bleibt gleich hoch");
    assert.equal(await js('document.querySelectorAll(".stufe .rechtsbuendig.geschaetzt").length'), 6, "alle bis auf die Grundlage sind geschätzt");
    assert.equal(await vorschauTaste(), "Vorschau rechnen");
    await bild("stufe-geschaetzt");
  },
  async "Kompakt exportiert: 720p, halbe Bildrate, Größe wie angekündigt"() {
    await rechnen();
    const etwa = await groesse("Größe etwa");
    await bild("stufe-gerechnet");
    const fertig = await exportieren("Kompakt");
    const [v, t] = [fertig.streams.find((s) => s.codec_type === "video"), fertig.streams.find((s) => s.codec_type === "audio")];
    assert.deepEqual([v.codec_name, v.height, t.channels], ["hevc", 720, 1], "die Quelle hat nur einen Tonkanal");
    assert.deepEqual(fertig.nummern, Array.from({ length: 500 }, (_, n) => n * 2));
    assert.ok(Math.abs(etwa / fertig.groesse - 1) < 0.25, `${etwa} angekündigt, ${fertig.groesse} geworden`);
  },
  async "Eigene Werte: Regler, Mono, Kilobit, H.264"() {
    await inReihe("Auflösung", "360p");
    await inReihe("Kanäle", "Mono");
    await inReihe("Kilobit/s", "32");
    await inReihe("Codec", "H.264");
    await js(`(() => { const e = document.querySelector('.blatt [aria-label="Qualität"]'); e.value = 30; e.dispatchEvent(new Event("input", { bubbles: true })); })(); 1`);
    await bis("übernommen", async () => { const o = await ausgabe(); return o.hoehe === 360 && o.mono && o.ton_datenrate === 32 && o.video === "h264" && o.qualitaet.guete === 30; }).catch(async (f) => { throw new Error(`${f.message} ${JSON.stringify(await ausgabe())}`); });
    assert.equal(await js('document.querySelectorAll(".stufe[aria-pressed=true]").length'), 0);
    const vorher = await groesse("Größe geschätzt");
    await inReihe("Auflösung", "720p");
    await bis("die Schätzung folgt sofort", async () => alsBytes((await zahlen())["Größe geschätzt"].wert) > vorher * 1.5, 2_000);
    await warten(1500);
    assert.equal(await vorschauTaste(), "Vorschau rechnen", "nichts rechnet von selbst");
    assert.notEqual(...(await js('[".stufe .geschaetzt", ".stufe b"].map((w) => getComputedStyle(document.querySelector(w)).color)')), "Geschätztes hat eine eigene Farbe");
  },
  async "Eine Änderung beim Rechnen bricht es ab"() {
    await rechnen();
    await inReihe("Auflösung", "1080p");
    await bis("vorherige Einstellung", () => js('document.querySelector(".fahne.rechts")?.innerText === "Vorherige Einstellung"'));
    await app.klick(".vergleich .taste");
    await bis("rechnet", async () => (await vorschauTaste()) === "Rechnet");
    await inReihe("Auflösung", "360p");
    await bis("wieder zu bestätigen", async () => (await vorschauTaste()) === "Vorschau rechnen", 2_000);
  },
  async "Zielgröße: passt sich ein und wird eingehalten"() {
    await inReihe("Codec", "HEVC");
    await taste("Zielgröße");
    await js(`(() => { const e = document.querySelector(".zielfeld"); e.value = "1,5"; e.dispatchEvent(new Event("input", { bubbles: true })); })(); 1`);
    await bis("Ziel übernommen", async () => (await ausgabe()).qualitaet.groesse === 1.5 * MB, 30_000);
    await groesse("Größe höchstens");
    assert.equal(await flaeche(), hoehe, "das Fenster bleibt gleich hoch");
    assert.equal(await js('!!document.querySelector(".kennzahl .geschaetzt")'), true);
    await rechnen();
    await bild("zielgroesse");
    const fertig = await exportieren("Ziel");
    assert.ok(fertig.groesse <= 1.5 * MB && fertig.groesse > 1.2 * MB, `${fertig.groesse}`);
  },
  async "Zu kleines Ziel sagt es vorher"() {
    await js(`(() => { const e = document.querySelector(".zielfeld"); e.value = "0,1"; e.dispatchEvent(new Event("input", { bubbles: true })); })(); 1`);
    await bis("Ziel übernommen", async () => (await ausgabe()).qualitaet.groesse === 0.1 * MB, 30_000);
    await groesse("Größe geschätzt");
    assert.match(await js('document.querySelector(".flaeche").innerText'), /Zu klein für diesen Film[\s\S]*mindestens/);
    await rechnen();
    assert.match(await js('document.querySelector(".flaeche").innerText'), /Zu klein für diesen Film/);
    await bild("zu-klein");
  },
  async "Probe spielt, Lupe vergrößert, Grenze folgt der Maus"() {
    await app.klick('.vergleich + .reihe button:first-child');
    await bis("spielt", () => js('(() => { const v = document.querySelector(".vergleich video"); return !v.paused && v.currentTime > 0.2 && v.videoWidth > 0; })()'));
    await bis("hört von selbst auf", () => js('document.querySelector(".vergleich video").classList.contains("weg")'), 8_000);
    await app.klick('.vergleich + .reihe button:last-child');
    const mitte = await app.mitte(".vergleich");
    await app.maus(mitte, { x: mitte.x - 100, y: mitte.y });
    await bis("Grenze links", () => js('parseFloat(document.querySelector(".vergleich").style.getPropertyValue("--trenner")) < 35'));
    assert.match(await js('document.querySelector(".vergleich .neu").style.backgroundSize'), /px/);
    await bild("lupe");
  },
  async "Zurück zu Wie Original und schließen"() {
    await taste("Wie Original");
    await bis("wie Original", async () => { const o = await ausgabe(); return o.video === "wie_quelle" && o.hoehe === null && o.bildrate === null && !o.mono; });
    await app.taste("Escape");
    await bis("zu", () => js('!document.querySelector(".blatt")'));
  },
};

let schlecht = 0;
for (const [name, pruefen] of Object.entries(pruefungen)) {
  try {
    await pruefen();
    assert.deepEqual(await app.abgelehnt(), []);
    console.log(`gut       ${name}`);
  } catch (f) {
    schlecht += 1;
    console.log(`SCHLECHT  ${name}\n          ${f.message}`);
    if (bilder) await app.bild(join(bilder, `schlecht-${schlecht}.png`)).catch(() => {});
  }
}
await app.beenden();
process.exitCode = schlecht ? 1 : 0;
