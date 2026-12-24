// Untertitel, Tonspur, Spracherkennung und die Übernahme früherer Projekte. Die Spracherkennung ist hier eine Attrappe
// auf diesem Rechner.
//
//   cargo build -p cuttoffl-app --features pruefstand && node app/pruefung/spuren.mjs [Teil des Namens]
import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { App, bis, ordner, warten } from "./stand.mjs";
import { eigenschaften, erzeugen, musik, pegel, weiss } from "./videos.mjs";

const wo = ordner();
const videos = join(wo, "videos");
mkdirSync(videos);
mkdirSync(join(wo, "daten"));
const a = erzeugen(join(videos, "a.mp4"), { bilder: 250 });
writeFileSync(join(videos, "a.srt"), "1\n00:00:01,000 --> 00:00:03,000\nGrüße vom See\n\n2\n00:00:06,000 --> 00:00:08,000\nBis bald\n");
const lied = musik(join(videos, "lied.wav"), 30, 1000);
// Diesen Ton spielt der Mac nicht selbst; er braucht eine Kopie.
const geige = musik(join(videos, "geige.ogg"), 4, 2000, ["-c:a", "libopus"]);

let traege = 0;
const gehoert = [];
const attrappe = createServer((frage, antwort) => {
  const teile = [];
  frage.on("data", (t) => teile.push(t));
  frage.on("end", async () => {
    antwort.setHeader("content-type", "application/json");
    if (frage.headers.authorization !== "Bearer geheim") return antwort.writeHead(401).end('{"error":{"message":"Kein Zugang"}}');
    if (frage.url === "/v1/dienste")
      return antwort.end(JSON.stringify({ data: [
        { kennung: "ohr", name: "Ohr 1", faehigkeiten: ["hoeren"], aufruf_erlaubt: true },
        { kennung: "ohr-2", name: "Ohr 2", faehigkeiten: ["hoeren"], aufruf_erlaubt: true },
        { kennung: "mund", name: "Mund", faehigkeiten: ["sprechen"], aufruf_erlaubt: true },
      ] }));
    gehoert.push({ weg: frage.url, laenge: Buffer.concat(teile).length, wav: Buffer.concat(teile).includes("RIFF") });
    await warten(traege);
    const worte = ["Hallo", "und", "willkommen."].map((word, i) => ({ word: ` ${word}`, start: 4 + i * 0.4, end: 4.4 + i * 0.4 }));
    antwort.end(JSON.stringify({ text: "", language: "de", segments: [{ start: 4, end: 5.2, text: "", words: worte }] }));
  });
});
await new Promise((da) => attrappe.listen(0, "127.0.0.1", da));
writeFileSync(join(wo, "daten/leitstelle.json"), JSON.stringify({ adresse: `http://127.0.0.1:${attrappe.address().port}`, modell: "ohr" }));
writeFileSync(join(wo, "daten/leitstelle.schluessel"), "geheim\n");

const app = await new App(wo).starten();
const projekt = () => app.js("window.__pruef.projekt");
const wird = (was, pruefen, frist) => bis(was, async () => { const p = await projekt(); return p && pruefen(p) && p; }, frist);
const springe = async (sekunde) => {
  await app.befehl("springen", { sprung: { art: "zu", zeit: sekunde * 1_000_000 } });
  await bis(`Sekunde ${sekunde}`, async () => (await app.js("window.__pruef.lage")).zeit === sekunde * 1_000_000);
};
const imBild = () => app.text(".schau .untertitel");
const s = (n) => Math.round(n * 1_000_000);
const nah = (ist, soll, spiel, was) => assert.ok(Math.abs(ist - soll) <= spiel, `${was}: ${ist} statt ${soll}`);
async function exportieren(name, ausgabe) {
  const { ausgabe: alt } = await projekt();
  await app.befehl("ausgabe_setzen", { ausgabe: { ...alt, ...ausgabe } });
  await app.befehl("exportieren", { name, ordner: null });
  await bis(`${name} ist fertig`, () => app.js(`window.__pruef.exporte?.fertig.some((e) => e.datei.includes(${JSON.stringify(name)}))`), 30_000);
  return join(wo, "filme", `${name}.mp4`);
}

const pruefungen = {
  async "SRT neben dem Video kommt mit und steht im Bild"() {
    await app.befehl("videos_aufnehmen", { pfade: [a] });
    await wird("zwei Zeilen", (p) => p.filmzeilen.length === 2);
    assert.equal(await app.js('document.querySelectorAll(".text").length'), 2);
    await springe(2);
    await bis("Text im Bild", async () => (await imBild()) === "Grüße vom See");
    await springe(4);
    await bis("kein Text im Bild", async () => (await imBild()) === null);
    await app.klick(".neben .tabs button:last-child");
    assert.deepEqual(await app.js('[...document.querySelectorAll(".zeile .wortlaut")].map((e) => e.textContent)'), ["Grüße vom See", "Bis bald"]);
  },
  async "Zeile einfügen und schreiben ist ein Schritt, leer bleibt nichts"() {
    const schreiben = (text) => app.js(`(() => { const e = document.querySelector(".zeile textarea"); e.value = ${JSON.stringify(text)}; e.blur(); })(); 1`);
    await app.menue("untertitel_neu");
    await bis("Feld offen", () => app.js('!!document.querySelector(".zeile textarea")'));
    await schreiben("Mitten im Film");
    await wird("geschrieben", (p) => p.untertitel.some((u) => u.text === "Mitten im Film" && u.von === 4_000_000 && u.bis === 6_000_000));
    await app.menue("zurueck");
    await wird("in einem Schritt weg", (p) => p.untertitel.length === 2);
    await app.menue("untertitel_neu");
    await bis("Feld offen", () => app.js('!!document.querySelector(".zeile textarea")'));
    await schreiben("  ");
    await wird("nichts bleibt", (p) => p.untertitel.length === 2);
  },
  async "Zeile ziehen: am Rand länger, in der Mitte verschoben, dann entfernt"() {
    const breite = await app.js('document.querySelector(".inhalt").getBoundingClientRect().width');
    const je = (breite - 12) / 10;
    let p = await app.mitte(".text:nth-child(2) .griff.r");
    await app.maus(p, { x: p.x + je, y: p.y });
    let u = (await wird("länger", (q) => q.untertitel[1].bis > s(8.5))).untertitel[1];
    nah(u.bis, s(9), s(0.1), "Ende");
    assert.equal(u.von, s(6));
    p = await app.mitte(".text:nth-child(2)");
    await app.maus(p, { x: p.x - je, y: p.y });
    u = (await wird("verschoben", (q) => q.untertitel[1].von < s(5.5))).untertitel[1];
    nah(u.bis - u.von, s(3), s(0.1), "Länge");
    await app.taste("Backspace");
    await wird("entfernt", (q) => q.untertitel.length === 1);
    await app.menue("zurueck");
    await app.menue("zurueck");
    await app.menue("zurueck");
    await wird("alles zurück", (q) => q.untertitel[1]?.von === s(6) && q.untertitel[1].bis === s(8));
  },
  async "Musik kommt an den Abspielkopf, klingt in der Vorschau und endet mit dem Film"() {
    await springe(2);
    await app.waehle(lied);
    await app.menue("musik_dazu");
    const t = (await wird("Musik da", (p) => p.tonspur[0]?.stand.art === "bereit")).tonspur[0];
    assert.deepEqual([t.ab, t.von, t.bis], [s(2), 0, s(30)]);
    assert.ok((await app.text(".wer")).includes("lied"), "sie ist gewählt");
    const film = await app.js('[document.querySelector(".lied").getBoundingClientRect().right, document.querySelector(".clip").getBoundingClientRect().right]');
    nah(film[0], film[1], 3, "rechtes Ende");
    await app.befehl("ton_aendern", { id: t.id, werte: { einblenden: s(2), lautstaerke: 50 }, zug: "x" });
    await app.befehl("videoton", { an: false });
    await wird("Videoton aus", (p) => p.videoton_aus && p.tonspur[0].einblenden === s(2));
    await app.ruhig();
    const probe = await app.tonprobe(join(wo, "probe.m4a"));
    const voll = pegel(lied, 5, 2, 1000);
    nah(pegel(probe, 6, 2, 1000), voll - 6, 0.6, "halbe Lautstärke in der Vorschau");
    nah(pegel(probe, 2.9, 0.2, 1000), voll - 12, 1.2, "Mitte der Einblendung in der Vorschau");
    assert.ok(pegel(probe, 0.2, 1.5, 1000) < -70 && pegel(probe, 6, 2, 440) < -60, "davor still, Videoton aus");
    assert.ok(eigenschaften(probe).format.duration < 10.2, "nicht länger als der Film");
    const fertig = await exportieren("Musik", { untertitel: "datei" });
    nah(pegel(fertig, 6, 2, 1000), voll - 6, 0.6, "halbe Lautstärke im Export");
    nah(pegel(fertig, 2.9, 0.2, 1000), voll - 12, 1.2, "Mitte der Einblendung im Export");
    assert.ok(pegel(fertig, 6, 2, 440) < -60);
    assert.match(readFileSync(fertig.replace(".mp4", ".srt"), "utf8"), /00:00:01,000 --> 00:00:03,000\s+Grüße vom See/);
    assert.ok((await projekt()).plan.kopiert > 0.9, "das Bild wird trotzdem kopiert");
  },
  async "Zweite Musik gleichzeitig, über eine Kopie; Ziehen, Teilen, Entfernen"() {
    await app.befehl("videoton", { an: true });
    await springe(4);
    await app.waehle(geige);
    await app.menue("musik_dazu");
    await wird("zweites Stück", (p) => p.tonspur[1]?.stand.art === "bereit");
    const [oben, unten] = await app.js('[...document.querySelectorAll(".lied")].map((e) => e.getBoundingClientRect().top)');
    assert.ok(unten > oben + 10, "beide sind zu sehen");
    await app.ruhig();
    const probe = await app.tonprobe(join(wo, "probe2.m4a"));
    for (const hertz of [440, 1000, 2000]) assert.ok(pegel(probe, 5, 2, hertz) > -45, `${hertz} Hertz fehlt`);
    assert.ok(pegel(probe, 8.5, 1, 2000) < -60);
    await springe(6);
    await app.taste("s");
    const drei = await wird("geteilt", (p) => p.tonspur.length === 3);
    assert.deepEqual(drei.tonspur.slice(1).map((t) => [t.ab, t.von]), [[s(4), 0], [s(6), s(2)]]);
    const je = ((await app.js('document.querySelector(".inhalt").getBoundingClientRect().width')) - 12) / 10;
    const p = await app.mitte(".lied:nth-child(3)");
    await app.maus(p, { x: p.x + je, y: p.y });
    const q = await wird("verschoben", (x) => x.tonspur[2].ab > s(6.5));
    nah(q.tonspur[2].ab, s(7), s(0.1), "Anfang");
    await app.taste("Backspace");
    await wird("entfernt", (x) => x.tonspur.length === 2);
    assert.ok(existsSync(geige), "die Datei bleibt");
  },
  async "Untertitel fest im Bild"() {
    const ohne = weiss(join(wo, "filme/Musik.mp4"), 2);
    const datei = await exportieren("Eingebrannt", { video: "h264", untertitel: "bild" });
    assert.ok(weiss(datei, 2) > ohne + 0.01, `Text fehlt: ${weiss(datei, 2)} gegen ${ohne}`);
    nah(weiss(datei, 4), weiss(join(wo, "filme/Musik.mp4"), 4), 0.004, "ohne Zeile kein Text");
    assert.ok(!existsSync(datei.replace(".mp4", ".srt")));
  },
  async "Spracherkennung schreibt Zeilen, lässt sich abbrechen und widerrufen"() {
    assert.ok(await app.js(`!!document.querySelector('[data-tut="untertitel_erkennen"]:not(:disabled)')`) || (await app.klick(".neben .tabs button:last-child"), true));
    traege = 20_000;
    await app.klick('[data-tut="untertitel_erkennen"]');
    await bis("läuft", () => app.js('!!document.querySelector(".untertitelliste [title=\\"Erkennung abbrechen\\"]")'));
    await bis("die Anfrage ist da", () => gehoert.length === 1);
    await app.klick('.untertitelliste [title="Erkennung abbrechen"]');
    await bis("gleich abgebrochen", () => app.js('!document.querySelector(".untertitelliste [title=\\"Erkennung abbrechen\\"]")'), 1_500);
    assert.equal((await projekt()).untertitel.length, 2);
    traege = 300;
    await app.klick('[data-tut="untertitel_erkennen"]');
    const p = await wird("erkannt", (x) => x.untertitel.length === 1);
    assert.deepEqual([p.untertitel[0].text, p.untertitel[0].von], ["Hallo und willkommen.", s(4)]);
    assert.ok(gehoert[1].weg === "/v1/dienste/ohr/v1/audio/transcriptions" && gehoert[1].wav && gehoert[1].laenge > 300_000);
    await app.menue("zurueck");
    await wird("widerrufen", (x) => x.untertitel.length === 2);
  },
  async "Modell wählen, Dienst weg: Klartext"() {
    await app.menue("einstellungen");
    await bis("verbunden", () => app.js('document.querySelector(".lampe.an") && document.querySelectorAll("select option").length === 2'));
    await app.js(`(() => { const e = document.querySelector("select"); e.value = "ohr-2"; e.dispatchEvent(new Event("change", { bubbles: true })); })(); 1`);
    await bis("gemerkt", () => JSON.parse(readFileSync(join(wo, "daten/leitstelle.json"), "utf8")).modell === "ohr-2");
    attrappe.close();
    attrappe.closeAllConnections();
    await app.klick('[title="Noch einmal prüfen"]');
    await bis("nicht erreichbar", () => app.js('!!document.querySelector(".lampe.aus")'), 12_000);
    assert.match(await app.text(".einstellung:has(.lampe) .leise"), /antwortet nicht/);
  },
  async "Frühere Projekte ansehen und übernehmen"() {
    const alt = join(wo, "alt/data");
    for (const n of ["db", "originals", "transcripts"]) mkdirSync(join(alt, n), { recursive: true });
    copyFileSync(a, join(alt, "originals/ab.mp4"));
    const db = new DatabaseSync(join(alt, "db/cuttoffl.db"));
    db.exec(`CREATE TABLE files (id TEXT, original_name TEXT, stored_name TEXT, path TEXT, video_codec TEXT, transcript_path TEXT);
      CREATE TABLE projects (id TEXT, name TEXT, source_file_id TEXT, edl_json TEXT, updated_at TEXT);
      INSERT INTO files VALUES ('v', 'See.mp4', 'ab.mp4', '/app/data/originals/ab.mp4', 'h264', NULL);
      INSERT INTO files VALUES ('w', 'Weg.mp4', 'cd.mp4', '/app/data/originals/cd.mp4', 'h264', NULL)`);
    const anlegen = db.prepare("INSERT INTO projects VALUES (?, ?, ?, ?, ?)");
    const schnitt = (id, von, ende) => JSON.stringify({ source_file_id: id, timeline: [{ id: "x", src_start: von, src_end: ende }] });
    anlegen.run("1", "Urlaub", "v", schnitt("v", 1, 4), "2026-01-02");
    anlegen.run("2", "Verschwunden", "w", schnitt("w", 0, 2), "2026-01-01");
    db.close();
    const vorher = readdirSync(join(wo, "daten/projekte")).length;
    await app.waehle(join(wo, "alt"));
    await app.klick('[data-tut="altprojekte"]');
    await bis("Auswahl", () => app.js('document.querySelectorAll(".ankreuzen").length === 2'));
    assert.match(await app.js('document.querySelectorAll(".ankreuzen")[1].innerText'), /Weg\.mp4/);
    await app.js('document.querySelectorAll(".ankreuzen")[1].click(); 1');
    await app.klick(".blatt footer .haupt");
    await bis("angelegt", () => readdirSync(join(wo, "daten/projekte")).length === vorher + 1);
    await bis("Liste", () => app.js('[...document.querySelectorAll(".projekt b")].some((e) => e.textContent === "Urlaub")'));
    await app.js('[...document.querySelectorAll(".projekt")].find((e) => e.innerText.includes("Urlaub")).querySelector(".oeffnen").click(); 1');
    const p = await wird("offen und gelesen", (x) => x.name === "Urlaub" && x.videos[0].stand.art === "bereit");
    assert.deepEqual([p.clips[0].von, p.clips[0].bis, p.videos[0].name], [s(1), s(4), "See.mp4"]);
    await app.waehle(alt);
    await app.menue("altprojekte");
    await bis("schon übernommen", () => app.js('document.querySelectorAll(".ankreuzen:disabled").length === 1'));
    await app.klick('.blatt [title="Schließen (Esc)"]');
  },
};

const nur = process.argv[2];
let schlecht = 0;
try {
  await app.js(`(async () => {
    const i = window.__TAURI_INTERNALS__;
    window.__pruef = {};
    for (const name of ["projekt", "lage", "exporte"])
      await i.invoke("plugin:event|listen", { event: name, target: { kind: "Any" }, handler: i.transformCallback((e) => (window.__pruef[name] = e.payload)) });
    window.__pruef.bereit = 1;
  })(); 1`);
  await bis("die Prüfung hört mit", () => app.js("window.__pruef.bereit"));
  for (const [name, pruefen] of Object.entries(pruefungen)) {
    if (nur && !name.includes(nur) && name !== Object.keys(pruefungen)[0]) continue;
    const start = performance.now();
    try {
      await pruefen();
      const abgelehnt = await app.abgelehnt();
      assert.deepEqual(abgelehnt, []);
      console.log(`gut       ${name} (${Math.round(performance.now() - start)} ms)`);
    } catch (f) {
      schlecht += 1;
      const p = await projekt();
      console.log(`SCHLECHT  ${name}\n${f.message}`, await app.abgelehnt(), JSON.stringify([p?.untertitel, p?.tonspur, await app.js("window.__pruef.lage")]));
      if (process.env.BILD) await app.bild(process.env.BILD);
      break;
    }
  }
} finally {
  attrappe.closeAllConnections();
  attrappe.close();
  await app.beenden();
  if (app.ausgabe) console.log(app.ausgabe);
  if (schlecht) console.log(`Liegt noch da: ${wo}`);
  else rmSync(wo, { recursive: true });
}
process.exit(schlecht ? 1 : 0);
