// Was die Oberfläche weiß. Alles über Projekt, Lage, Exporte und Einstellungen kommt von der Hülle und wird hier nur
// gehalten; eigenes sind Auswahl, Seite und Maßstab.

import { listen } from "@tauri-apps/api/event";
import type { Anfang } from "../vertrag/Anfang";
import type { Altprojektstand } from "../vertrag/Altprojektstand";
import type { Einstellungen } from "../vertrag/Einstellungen";
import type { Erkennung } from "../vertrag/Erkennung";
import type { Exporte } from "../vertrag/Exporte";
import type { Lage } from "../vertrag/Lage";
import type { Projekteintrag } from "../vertrag/Projekteintrag";
import type { Projektstand } from "../vertrag/Projektstand";
import type { Rahmen } from "../vertrag/Rahmen";
import { fragen } from "./huelle";
import { melden } from "./meldungen.svelte";

export type Seite = "projekte" | "schnitt" | "exporte" | "einstellungen" | "hilfe";

/** Was gerade gewählt ist: ein Clip, ein Stück der Tonspur oder eine Zeile Untertitel */
export interface Wahl {
  art: "clip" | "ton" | "untertitel";
  id: string;
}

/** Eine Zeile Untertitel dort, wo sie gerade läuft: im Film oder im aufgeschlagenen Original */
export interface Textzeile {
  id: string;
  clip: string | null;
  von: number;
  bis: number;
  text: string;
}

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
  wahl = $state.raw<Wahl | null>(null);
  reiter = $state<"clip" | "untertitel">("clip");
  /** Die Zeile Untertitel, deren Text gerade geschrieben wird */
  schreibt = $state<string | null>(null);
  /** Ein Dienst, der Gesprochenes erkennt, ist eingerichtet */
  erkennt = $state(false);
  erkennungen = $state.raw<Erkennung[]>([]);
  /** Frühere Projekte aus diesem Ordner stehen zur Auswahl */
  frueher = $state.raw<{ ordner: string; projekte: Altprojektstand[] } | null>(null);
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

  /** Der gewählte Clip */
  get clip(): string | null {
    return this.wahl?.art === "clip" ? this.wahl.id : null;
  }
  waehlen(art: Wahl["art"], id: string | null | undefined): void {
    this.wahl = id ? { art, id } : null;
    if (id) this.reiter = art === "untertitel" ? "untertitel" : "clip";
  }

  gewaehlt = $derived(this.projekt?.clips.find((c) => c.id === this.clip) ?? null);
  stueck = $derived(this.wahl?.art === "ton" ? (this.projekt?.tonspur.find((t) => t.id === this.wahl?.id) ?? null) : null);
  video = (id: string) => this.projekt?.videos.find((v) => v.id === id);
  /** Farbklasse eines Videos */
  farbe = (id: string) => `q${((this.projekt?.videos.findIndex((v) => v.id === id) ?? 0) % 5) + 1}`;
  unterDemKopf = $derived.by(() => {
    const zeit = this.lage.zeit;
    return this.projekt?.clips.findLast((c) => c.ab <= zeit) ?? null;
  });
  /** Das Video, das gerade zu sehen ist */
  zuSehen = $derived(this.lage.original ?? this.unterDemKopf?.video ?? null);
  /** Die Untertitel zu dem, was der Schirm zeigt */
  zeilen = $derived.by((): Textzeile[] => {
    const { untertitel = [], filmzeilen = [] } = this.projekt ?? {};
    const original = this.lage.original;
    if (original) return untertitel.filter((u) => u.video === original).map((u) => ({ ...u, clip: null }));
    const texte = new Map(untertitel.map((u) => [u.id, u.text]));
    return filmzeilen.map((f) => ({ id: f.untertitel, clip: f.clip, von: f.von, bis: f.bis, text: texte.get(f.untertitel) ?? "" }));
  });
  /** Was jetzt im Bild steht */
  jetzt = $derived(this.zeilen.filter((u) => u.von <= this.lage.zeit && this.lage.zeit < u.bis));
}

export const z = new Zustand();

function projektAngekommen(neu: Projektstand | null): void {
  const anderes = neu?.id !== z.projekt?.id;
  z.projekt = neu;
  if (anderes) {
    z.wahl = null;
    z.schreibt = null;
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
    listen<Erkennung[]>("erkennungen", (e) => (z.erkennungen = e.payload)),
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
    erkennt: anfang.erkennt,
    erkennungen: anfang.erkennungen,
  });
  projektAngekommen(anfang.projekt);
  z.bereit = true;
}

export async function projekteLesen(): Promise<void> {
  z.projekte = await fragen<Projekteintrag[]>("projekte");
}
