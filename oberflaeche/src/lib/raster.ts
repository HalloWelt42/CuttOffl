// Rechnen für die Schnittleiste: welche Vorschaubilder wo stehen, welche Zeitmarken passen und wohin ein Clip fällt.

import { SEKUNDE } from "./form";

export interface Ausschnitt {
  von: number;
  bis: number;
  px: number;
  /** So breit soll ein Bild ungefähr werden */
  breite: number;
  links: number;
  rechts: number;
}

export function bilderreihe(a: Ausschnitt): { zeit: number; spielraum: number; links: number; breite: number }[] {
  const jeMikro = a.px / SEKUNDE;
  // Zweierschritte: Beim Vergrößern kommen Bilder dazwischen, die vorhandenen bleiben gültig.
  const schritt = 2 ** Math.round(Math.log2(a.breite / jeMikro));
  const anfang = Math.max(a.von, a.von + a.links / jeMikro);
  const ende = Math.min(a.bis, a.von + a.rechts / jeMikro);
  const reihe = [];
  for (let k = Math.floor(anfang / schritt); k * schritt < ende; k += 1) {
    const mitte = Math.min(a.bis - 1, Math.max(a.von, (k + 0.5) * schritt));
    // Jedes frühere Bild derselben Kachel tut es auch.
    const spielraum = Math.max(0, mitte - Math.max(a.von, k * schritt));
    reihe.push({ zeit: Math.round(mitte), spielraum, links: (k * schritt - a.von) * jeMikro, breite: schritt * jeMikro });
  }
  return reihe;
}

const SCHRITTE = [1, 2, 5, 10, 20, 30, 60, 120, 300, 600, 1800, 3600];

/** Zeitmarken im sichtbaren Ausschnitt, in Mikrosekunden, nie enger als `abstand` Punkte. */
export function zeitmarken(dauer: number, px: number, abstand: number, links: number, rechts: number): number[] {
  const schritt = SCHRITTE.find((s) => s * px > abstand) ?? 7200;
  const marken = [];
  const ende = Math.min(dauer / SEKUNDE, rechts / px);
  for (let t = Math.floor(Math.max(0, links / px) / schritt) * schritt; t <= ende; t += schritt) marken.push(t * SEKUNDE);
  return marken;
}

/** An welchen Platz ein gezogener Clip käme und wo die Lücke dafür ist. */
export function einschub(clips: { id: string; von: number; bis: number }[], id: string, zeit: number) {
  let ab = 0;
  let platz = 0;
  let stelle = 0;
  let k = 0;
  for (const c of clips) {
    const laenge = c.bis - c.von;
    if (c.id !== id) {
      k += 1;
      if (zeit > ab + laenge / 2) {
        platz = k;
        stelle = ab + laenge;
      }
    }
    ab += laenge;
  }
  return { platz, stelle };
}

/** Was von einem Clip nicht unverändert übernommen wird, als Anteile seiner Länge. */
export function neuGerechnet(c: { von: number; bis: number; kopiert: [number, number][] }): [number, number][] {
  const luecken: [number, number][] = [];
  let ab = c.von;
  for (const [a, b] of [...c.kopiert, [c.bis, c.bis] as const]) {
    if (a > ab) luecken.push([(ab - c.von) / (c.bis - c.von), (a - c.von) / (c.bis - c.von)]);
    ab = b;
  }
  return luecken;
}

/** Zusammengefasste Stücke, die ein Film von einem Video nicht benutzt, in seinen Zeiten. */
export function ungenutzt(dauer: number, genutzt: { von: number; bis: number }[]): [number, number][] {
  const weg: [number, number][] = [];
  let ab = 0;
  for (const c of [...genutzt].sort((a, b) => a.von - b.von)) {
    if (c.von > ab) weg.push([ab, c.von]);
    ab = Math.max(ab, c.bis);
  }
  if (ab < dauer) weg.push([ab, dauer]);
  return weg;
}

/** Verteilt Stücke auf Bahnen, in denen sich keine zwei überdecken. */
export function bahnen(stuecke: { id: string; ab: number; von: number; bis: number }[]): Map<string, number> {
  const enden: number[] = [];
  const platz = new Map<string, number>();
  for (const s of [...stuecke].sort((a, b) => a.ab - b.ab)) {
    const frei = enden.findIndex((ende) => ende <= s.ab);
    const bahn = frei < 0 ? enden.length : frei;
    enden[bahn] = s.ab + s.bis - s.von;
    platz.set(s.id, bahn);
  }
  return platz;
}
