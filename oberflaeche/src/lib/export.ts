// Rechnen am Export, ohne Fenster: welche Art gewählt ist, wie Werte heißen, was eine Güte bedeutet.

import type { Aufloesung } from "../vertrag/Aufloesung";
import type { Ausgabe } from "../vertrag/Ausgabe";
import type { Bildrate } from "../vertrag/Bildrate";
import type { Planstand } from "../vertrag/Planstand";
import type { Stufenstand } from "../vertrag/Stufenstand";
import type { Stufenname } from "../vertrag/Stufenname";

export const MB = 1_000_000;
export const ZIELE = [8, 10, 16, 25, 50, 100, 250];
export const TONRATEN = [192, 128, 96, 64, 48, 32];
/** Darunter wird das Bild nur schlechter, aber nicht mehr verlässlich kleiner. */
export const GUETE_MINDESTENS = 15;
export const GUETE_HOECHSTENS = 100;

export type Art = "original" | "stufe" | "ziel";

export const STUFENNAMEN: Record<Stufenname, string> = {
  sehr_hoch: "Sehr hoch",
  hoch: "Hoch",
  mittel: "Mittel",
  kompakt: "Kompakt",
  klein: "Klein",
  sehr_klein: "Sehr klein",
  winzig: "Winzig",
};

export function artVon(a: Ausgabe): Art {
  if ("groesse" in a.qualitaet) return "ziel";
  return a.video === "wie_quelle" && a.hoehe === null && a.bildrate === null ? "original" : "stufe";
}

export const aufloesungsname = ({ name }: Aufloesung) => (name === 2160 ? "4K" : `${name}p`);
/** 29,97 heißt überall 30, 12,5 bleibt 12,5. */
export function ratenname({ bilder }: Bildrate): string {
  const ganz = Math.round(bilder);
  return Math.abs(bilder - ganz) < 0.1 ? String(ganz) : bilder.toFixed(1).replace(".", ",");
}

export const aufloesungVon = (plan: Planstand, a: Ausgabe) =>
  plan.aufloesungen.find((x) => x.hoehe === a.hoehe) ?? { name: a.hoehe ?? 0, hoehe: a.hoehe };
export const bildrateVon = (plan: Planstand, a: Ausgabe) =>
  plan.bildraten.find((x) => x.wahl === a.bildrate) ?? { bilder: a.bildrate ?? 0, wahl: a.bildrate };

/** Stimmt alles, was diese Stufe einstellt? Der Codec gehört nicht dazu, ohne Ton auch dessen Werte nicht. */
export function istStufe(a: Ausgabe, s: Stufenstand): boolean {
  const b = s.ausgabe;
  const ton = a.ton === "ohne" || (a.ton_datenrate === b.ton_datenrate && a.mono === b.mono);
  return ton && a.hoehe === b.hoehe && a.bildrate === b.bildrate && gueteVon(a) === gueteVon(b);
}

export const gueteVon = (a: Ausgabe) => ("guete" in a.qualitaet ? a.qualitaet.guete : null);
export const zielVon = (a: Ausgabe) => ("groesse" in a.qualitaet ? a.qualitaet.groesse : null);

/** Was der Nutzer als Größe eintippt, in Bytes; nichts, wenn es keine ist. */
export function zielLesen(text: string): number | null {
  const wert = Number(text.trim().replace(",", "."));
  return text.trim() && wert >= 0.1 && wert <= 1_000_000 ? Math.round(wert * MB) : null;
}
export const zielText = (bytes: number) => String(Math.round((bytes / MB) * 100) / 100).replace(".", ",");

/** Eine Größe zum Anfangen: 25 MB, bei kleinen Filmen weniger als das Original */
export function erstesZiel(originalgroesse: number): number {
  const passend = ZIELE.map((w) => w * MB).filter((w) => w <= Math.min(25 * MB, originalgroesse * 0.7));
  return passend.at(-1) ?? Math.max(MB / 10, Math.round((originalgroesse * 0.5) / (MB / 10)) * (MB / 10));
}

export interface Urteil {
  icon: string;
  farbe: "gut" | "" | "schlecht";
  text: string;
}
export function urteil(guete: number, zuKlein: boolean): Urteil {
  if (zuKlein || guete < 24) return { icon: "triangle-exclamation", farbe: "schlecht", text: "Zu klein für diesen Film" };
  if (guete < 38) return { icon: "circle-info", farbe: "", text: "Weich, bei Bewegung sichtbar" };
  if (guete < 55) return { icon: "check", farbe: "gut", text: "Gut anzusehen" };
  return { icon: "check", farbe: "gut", text: "Kaum vom Original zu unterscheiden" };
}
