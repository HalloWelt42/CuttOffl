// Prüfvideos mit ihrer Bildnummer in jedem Bild (oben 16 helle oder dunkle Felder, die Nummer als Binärzahl) und das
// Lesen dieser Nummern aus fertigen Videos und aus Bildern des Fensters.
import { execFileSync, spawnSync } from "node:child_process";

const FELDER = 16;
const ffmpeg = (args, input) => execFileSync("ffmpeg", ["-v", "error", "-y", ...args], { input, maxBuffer: 1 << 28 });

export function erzeugen(datei, { bilder, rate = 25, groesse = "1280x720", kodierer = ["-c:v", "libx264", "-g", "50", "-pix_fmt", "yuv420p"], ton = ["-c:a", "aac"] }) {
  const nummern = Buffer.alloc(bilder * FELDER * 2);
  for (let n = 0; n < bilder; n += 1)
    for (let f = 0; f < FELDER * 2; f += 1) nummern[n * FELDER * 2 + f] = (n >> (f % FELDER)) & 1 ? 220 : 30;
  const [b, h] = groesse.split("x").map(Number);
  const dauer = bilder / rate;
  const quellen = ["-f", "lavfi", "-i", `testsrc2=s=${groesse}:r=${rate}`, "-f", "lavfi", "-i", `sine=frequency=440:duration=${dauer}`];
  const streifen = ["-f", "rawvideo", "-pix_fmt", "gray", "-s", `${FELDER}x2`, "-r", String(rate), "-i", "-"];
  const filter = `[2:v]scale=${b}:${Math.round(h / 12) * 2}:flags=neighbor[s];[0:v][s]overlay=0:0[v]`;
  ffmpeg([...quellen, ...streifen, "-filter_complex", filter, "-map", "[v]", "-map", "1:a", "-frames:v", String(bilder), "-t", String(dauer), ...kodierer, ...ton, datei], nummern);
  return datei;
}

const alsNummern = (roh) =>
  Array.from({ length: roh.length / FELDER }, (_, n) =>
    roh.subarray(n * FELDER, (n + 1) * FELDER).reduce((summe, hell, f) => summe + (hell > 125 ? 1 << f : 0), 0));

/** Die Nummern aller Bilder eines Videos. Der Streifen ist ein Sechstel hoch, gelesen wird seine Mitte. */
export const nummern = (datei) =>
  alsNummern(ffmpeg(["-i", datei, "-vf", `crop=iw:ih/24:0:ih/16,scale=${FELDER}:1:flags=area,format=gray`, "-f", "rawvideo", "-"]));

/** Die Nummer des Bildes, das im Fenster zu sehen ist; `r` ist sein Platz in Punkten, `fenster` die Breite der Seite. */
export function nummerImFenster(bild, r, fenster) {
  const { width } = eigenschaften(bild).streams[0];
  if (width % fenster) throw new Error(`Das Bild des Fensters ist ${width} breit, die Seite ${fenster}`);
  const f = `(iw/${fenster})`;
  const schnitt = `crop=${r.breite}*${f}:${r.hoehe / 24}*${f}:${r.x}*${f}:${r.y + r.hoehe / 16}*${f}`;
  return alsNummern(ffmpeg(["-i", bild, "-vf", `${schnitt},scale=${FELDER}:1:flags=area,format=gray`, "-f", "rawvideo", "-"]))[0];
}

export function eigenschaften(datei) {
  const roh = execFileSync("ffprobe", ["-v", "error", "-show_streams", "-show_format", "-of", "json", datei]);
  return JSON.parse(roh);
}

/** Der mittlere Pegel eines Abschnitts in Dezibel, auf Wunsch nur um eine Tonhöhe herum. */
export function pegel(datei, ab, dauer, hertz) {
  const enger = hertz ? `bandpass=f=${hertz}:w=40,bandpass=f=${hertz}:w=40,` : "";
  const lauf = spawnSync("ffmpeg", ["-hide_banner", "-i", datei, "-map", "0:a", "-af", `atrim=${ab}:${ab + dauer},${enger}volumedetect`, "-f", "null", "-"], { encoding: "utf8" });
  return Number(/mean_volume: (-?[\d.]+|-inf)/.exec(lauf.stderr)?.[1].replace("-inf", "-Infinity"));
}

/** Musik für die Prüfung: ein gleichmäßiger Ton */
export function musik(datei, dauer, hertz, kodierer = []) {
  ffmpeg(["-f", "lavfi", "-i", `sine=frequency=${hertz}:duration=${dauer}:sample_rate=48000`, ...kodierer, datei]);
  return datei;
}

/** Wie viel Weiß im unteren Fünftel eines Bildes steht, als Anteil; dort stehen die Untertitel. */
export function weiss(datei, sekunde) {
  const roh = ffmpeg(["-ss", String(sekunde), "-i", datei, "-frames:v", "1", "-vf", "crop=iw*0.9:ih/5:iw*0.05:ih*4/5,format=gray", "-f", "rawvideo", "-"]);
  return roh.reduce((n, h) => n + (h > 240 ? 1 : 0), 0) / roh.length;
}
