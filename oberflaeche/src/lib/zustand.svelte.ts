// Was die Oberfläche weiß. Alles über Projekt, Lage, Exporte und Einstellungen kommt von der Hülle und wird hier nur
// gehalten; eigenes sind Auswahl, Seite und Maßstab.

import { listen } from "@tauri-apps/api/event";
import type { Anfang } from "../vertrag/Anfang";
import type { Einstellungen } from "../vertrag/Einstellungen";
import type { Exporte } from "../vertrag/Exporte";
import type { Lage } from "../vertrag/Lage";
import type { Projekteintrag } from "../vertrag/Projekteintrag";
import type { Projektstand } from "../vertrag/Projektstand";
import type { Rahmen } from "../vertrag/Rahmen";
import { fragen } from "./huelle";
import { melden } from "./meldungen.svelte";

export type Seite = "projekte" | "schnitt" | "exporte" | "einstellungen" | "hilfe";

class Zustand {
  bereit = $state(false);
  fassung = $state("");
  filme = $state("");
  einstellungen = $state.raw<Einstellungen>({ thema: "dunkel", schrift: 0, schmal: false, exportordner: null });
  projekte = $state.raw<Projekteintrag[]>([]);
  projekt = $state.raw<Projektstand | null>(null);
  exporte = $state.raw<Exporte>({ auftraege: [], fertig: [] });
  lage = $state.raw<Lage>({ zeit: 0, laeuft: false, original: null });

  seite = $state<Seite>("projekte");
  /** Der gewählte Clip */
  clip = $state<string | null>(null);
  /** Das Video, dessen Original über dem Schnitt aufgeschlagen ist, und die Marken darin */
  original = $state<{ video: string; ein: number; aus: number } | null>(null);
  /** Punkte je Sekunde auf der Schnittleiste; ohne Angabe passt alles ins Fenster */
  massstab = $state<number | null>(null);
  exportblatt = $state(false);
  vollbild = $state(false);
  /** Wo das Bild des Players durchscheint */
  loch = $state.raw<Rahmen | null>(null);
  /** Exporte ab hier sind in dieser Sitzung fertig geworden */
  readonly beginn = Math.floor(Date.now() / 1000);

  gewaehlt = $derived(this.projekt?.clips.find((c) => c.id === this.clip) ?? null);
  video = (id: string) => this.projekt?.videos.find((v) => v.id === id);
  /** Farbklasse eines Videos */
  farbe = (id: string) => `q${((this.projekt?.videos.findIndex((v) => v.id === id) ?? 0) % 5) + 1}`;
  unterDemKopf = $derived.by(() => {
    const zeit = this.lage.zeit;
    return this.projekt?.clips.findLast((c) => c.ab <= zeit) ?? null;
  });
}

export const z = new Zustand();

function projektAngekommen(neu: Projektstand | null): void {
  const anderes = neu?.id !== z.projekt?.id;
  z.projekt = neu;
  if (anderes) {
    z.clip = null;
    z.original = null;
    z.massstab = null;
    z.exportblatt = false;
    if (neu) z.seite = "schnitt";
    else if (z.seite === "schnitt") z.seite = "projekte";
  }
  if (z.original && !neu?.videos.some((v) => v.id === z.original?.video)) z.original = null;
}

/** Holt den Stand der Hülle und hört ab dann auf ihre Ereignisse. */
export async function beginnen(): Promise<void> {
  await Promise.all([
    listen<Projektstand | null>("projekt", (e) => projektAngekommen(e.payload)),
    listen<Lage>("lage", (e) => (z.lage = e.payload)),
    listen<Exporte>("exporte", (e) => (z.exporte = e.payload)),
    listen<Einstellungen>("einstellungen", (e) => (z.einstellungen = e.payload)),
    listen<string>("fehler", (e) => melden(e.payload)),
  ]);
  const anfang = await fragen<Anfang>("anfang");
  Object.assign(z, {
    fassung: anfang.fassung,
    filme: anfang.filme,
    einstellungen: anfang.einstellungen,
    projekte: anfang.projekte,
    exporte: anfang.exporte,
    lage: anfang.lage,
  });
  projektAngekommen(anfang.projekt);
  z.bereit = true;
}

export async function projekteLesen(): Promise<void> {
  z.projekte = await fragen<Projekteintrag[]>("projekte");
}
