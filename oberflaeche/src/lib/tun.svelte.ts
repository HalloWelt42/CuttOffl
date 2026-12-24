// Alles, was man tun kann: für Tasten im Fenster, Tastatur und Menüleiste dieselbe Liste mit denselben Kennungen
// (app/src-tauri/src/menue.rs). `geht` sagt, ob es gerade wirkt; sonst ist Taste und Menüpunkt gesperrt.

import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Einstellungen } from "../vertrag/Einstellungen";
import type { Sprung } from "../vertrag/Sprung";
import { ohneEndung, dateiname } from "./form";
import { befehl, fliessend, fragen } from "./huelle";
import { projekteLesen, z, type Seite } from "./zustand.svelte";

export interface Tat {
  tu: () => unknown;
  geht?: () => boolean;
}

/** Punkte je Sekunde, die gerade gelten; die Schnittleiste schreibt sie hinein. */
export const leiste = { px: 10 };
const ENGSTENS = 0.05;
const WEITESTENS = 400;

const springen = (sprung: Sprung) => befehl("springen", { sprung });
export const springeZu = (zeit: number) =>
  fliessend("springen", { sprung: { art: "zu", zeit: Math.round(zeit) } satisfies Sprung });
export const einstellen = (neu: Partial<Einstellungen>) => {
  // Gleich anzeigen, damit zwei schnelle Klicks aufeinander aufbauen.
  z.einstellungen = { ...z.einstellungen, ...neu };
  return befehl("einstellungen_setzen", { werte: z.einstellungen });
};
export const zoom = (faktor: number) => {
  z.massstab = Math.min(WEITESTENS, Math.max(ENGSTENS, leiste.px * faktor));
};

/** Zeigt wieder den Film statt eines Originals. */
export async function filmZeigen(): Promise<void> {
  if (z.lage.original) await befehl("original", { video: null });
}

/** Schlägt das Original eines Videos auf; noch einmal schließt es. */
export async function originalZeigen(video: string): Promise<void> {
  if (z.original?.video === video) return originalSchliessen();
  z.original = { video, ein: 0, aus: 0 };
  await befehl("original", { video });
}

export async function originalSchliessen(): Promise<void> {
  z.original = null;
  await filmZeigen();
}

export async function clipWaehlen(id: string): Promise<void> {
  z.clip = id;
  const clip = z.projekt?.clips.find((c) => c.id === id);
  await filmZeigen();
  if (clip) springeZu(clip.ab);
}

export async function anfuegen(video: string): Promise<void> {
  z.clip = (await befehl<string>("clip_einfuegen", { video, stelle: null, nach: null })) ?? z.clip;
}

/** Legt mit diesen Videos ein neues Projekt an. */
export async function neuMit(pfade: string[]): Promise<void> {
  const erstes = pfade[0];
  if (!erstes) return;
  await befehl("projekt_neu", { name: ohneEndung(dateiname(erstes)) });
  await befehl("videos_aufnehmen", { pfade });
}

/** Videos auf dem Fenster: im Schnitt kommen sie dazu, sonst entsteht ein neues Projekt. */
export const ablegen = (pfade: string[]) =>
  z.seite === "schnitt" && z.projekt ? befehl("videos_aufnehmen", { pfade }) : neuMit(pfade);

export async function neuZuordnen(id: string): Promise<void> {
  const [pfad] = await fragen<string[]>("videos_waehlen", { mehrere: false });
  if (pfad) await befehl("video_zuordnen", { id, pfad });
}

export async function gehe(seite: Seite): Promise<void> {
  if (seite !== "schnitt" && z.lage.laeuft) await befehl("spielen", { an: false });
  if (seite === "projekte") await projekteLesen();
  z.exportblatt = false;
  z.seite = seite;
}

async function vollbild(an: boolean): Promise<void> {
  z.vollbild = an;
  await getCurrentWindow().setFullscreen(an);
}

const imSchnitt = () => z.seite === "schnitt" && z.projekt !== null && !z.exportblatt;
const hatClips = () => imSchnitt() && z.projekt!.clips.length > 0;
const zeigtBild = () => hatClips() || (imSchnitt() && z.lage.original !== null);
const imOriginal = () => imSchnitt() && z.original !== null && z.lage.original === z.original.video;
const markiert = () => imSchnitt() && z.original !== null && z.original.aus > z.original.ein;
const mitteImClip = () => {
  const c = z.unterDemKopf;
  return hatClips() && !z.lage.original && c !== null && z.lage.zeit > c.ab;
};
const thema = (wahl: Einstellungen["thema"]): Tat => ({ tu: () => einstellen({ thema: wahl }) });
const schrift = (d: number): Tat => ({
  tu: () => einstellen({ schrift: z.einstellungen.schrift + d }),
  geht: () => z.einstellungen.schrift + d >= 0 && z.einstellungen.schrift + d <= 2,
});

const taten = {
  projekt_neu: { tu: () => befehl("projekt_neu", { name: "" }) },
  oeffnen: { tu: async () => neuMit(await fragen<string[]>("videos_waehlen", { mehrere: true })) },
  video_dazu: {
    tu: async () => {
      const pfade = await fragen<string[]>("videos_waehlen", { mehrere: true });
      if (pfade.length) await befehl("videos_aufnehmen", { pfade });
    },
    geht: () => z.projekt !== null,
  },
  export: {
    tu: async () => {
      if (z.lage.laeuft) await befehl("spielen", { an: false });
      z.exportblatt = true;
    },
    geht: () => hatClips() && z.projekt!.plan !== null,
  },
  spielen: { tu: () => befehl("spielen", { an: !z.lage.laeuft }), geht: zeigtBild },
  teilen: {
    tu: async () => {
      z.clip = (await befehl<string>("clip_teilen")) ?? z.clip;
    },
    geht: mitteImClip,
  },
  entfernen: {
    tu: async () => {
      const clips = z.projekt?.clips ?? [];
      const platz = clips.findIndex((c) => c.id === z.clip);
      const danach = clips[platz + 1] ?? clips[platz - 1];
      await befehl("clip_entfernen", { id: z.clip });
      z.clip = danach?.id ?? null;
    },
    geht: () => hatClips() && z.gewaehlt !== null,
  },
  schnitt_zurueck: { tu: () => springen({ art: "schnitt", vor: false }), geht: zeigtBild },
  schnitt_vor: { tu: () => springen({ art: "schnitt", vor: true }), geht: zeigtBild },
  bild_zurueck: { tu: () => springen({ art: "bilder", anzahl: -1 }), geht: zeigtBild },
  bild_vor: { tu: () => springen({ art: "bilder", anzahl: 1 }), geht: zeigtBild },
  zehn_zurueck: { tu: () => springen({ art: "bilder", anzahl: -10 }), geht: zeigtBild },
  zehn_vor: { tu: () => springen({ art: "bilder", anzahl: 10 }), geht: zeigtBild },
  sekunden_zurueck: { tu: () => springen({ art: "sekunden", anzahl: -5 }), geht: zeigtBild },
  sekunden_vor: { tu: () => springen({ art: "sekunden", anzahl: 5 }), geht: zeigtBild },
  marke_ein: {
    tu: () => {
      const o = z.original!;
      z.original = { ...o, ein: z.lage.zeit, aus: o.aus > z.lage.zeit ? o.aus : 0 };
    },
    geht: imOriginal,
  },
  marke_aus: {
    tu: () => (z.original = { ...z.original!, aus: z.lage.zeit }),
    geht: () => imOriginal() && z.lage.zeit > z.original!.ein,
  },
  uebernehmen: {
    tu: async () => {
      const { video, ein, aus } = z.original!;
      const neu = await befehl<string>("clip_einfuegen", { video, stelle: [ein, aus], nach: z.clip });
      if (!neu) return;
      z.clip = neu;
      if (z.original) z.original = { ...z.original, ein: 0, aus: 0 };
    },
    geht: markiert,
  },
  original_zu: { tu: originalSchliessen, geht: () => imSchnitt() && z.original !== null },
  zurueck: { tu: () => befehl("zuruecknehmen"), geht: () => imSchnitt() && z.projekt!.zurueck },
  vor: { tu: () => befehl("wiederholen"), geht: () => imSchnitt() && z.projekt!.vor },
  thema_dunkel: thema("dunkel"),
  thema_hell: thema("hell"),
  thema_system: thema("system"),
  schrift_groesser: schrift(1),
  schrift_kleiner: schrift(-1),
  schmal: { tu: () => einstellen({ schmal: !z.einstellungen.schmal }) },
  zoom_rein: { tu: () => zoom(1.4), geht: hatClips },
  zoom_raus: { tu: () => zoom(1 / 1.4), geht: hatClips },
  zoom_alles: { tu: () => (z.massstab = null), geht: () => hatClips() && z.massstab !== null },
  vollbild: { tu: () => vollbild(!z.vollbild), geht: zeigtBild },
  einstellungen: { tu: () => gehe("einstellungen") },
  hilfe: { tu: () => gehe("hilfe") },
} satisfies Record<string, Tat>;

export type Tatname = keyof typeof taten;
const alle: Record<string, Tat> = taten;

export const geht = (name: Tatname) => alle[name]?.geht?.() ?? true;

export function tu(name: Tatname): void {
  if (geht(name)) void alle[name]?.tu();
}

const imTextfeld = () => document.activeElement instanceof HTMLInputElement && document.activeElement.type === "text";

export function ausDemMenue(name: string): void {
  // Widerrufen meint im Textfeld das Getippte.
  if ((name === "zurueck" || name === "vor") && imTextfeld()) {
    document.execCommand(name === "zurueck" ? "undo" : "redo");
  } else if (name in taten) tu(name as Tatname);
}

/** Was die Menüleiste wissen muss. */
export function menuestand(): { gesperrt: string[]; haken: string[] } {
  const haken = [`thema_${z.einstellungen.thema}`];
  if (z.einstellungen.schmal) haken.push("schmal");
  // Im Textfeld bleiben Widerrufen und Wiederholen immer frei.
  const immer = new Set(z.exportblatt || z.seite === "projekte" ? ["zurueck", "vor"] : []);
  const gesperrt = Object.keys(taten).filter((n) => !immer.has(n) && !geht(n as Tatname));
  return { gesperrt, haken };
}

const TASTEN: Record<string, Tatname> = {
  " ": "spielen",
  ArrowLeft: "bild_zurueck",
  ArrowRight: "bild_vor",
  "shift+ArrowLeft": "zehn_zurueck",
  "shift+ArrowRight": "zehn_vor",
  ArrowUp: "schnitt_zurueck",
  ArrowDown: "schnitt_vor",
  j: "sekunden_zurueck",
  k: "spielen",
  l: "sekunden_vor",
  s: "teilen",
  Backspace: "entfernen",
  Delete: "entfernen",
  i: "marke_ein",
  o: "marke_aus",
  Enter: "uebernehmen",
  f: "vollbild",
  "shift+z": "zoom_alles",
};

export function taste(e: KeyboardEvent): void {
  if (e.metaKey || e.ctrlKey || e.altKey || imTextfeld() || z.exportblatt) return;
  const zeichen = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (zeichen === "Escape") {
    if (z.vollbild) void vollbild(false);
    else tu("original_zu");
    return e.preventDefault();
  }
  // Auf einer angewählten Taste löst die Eingabetaste diese aus.
  if (zeichen === "Enter" && document.activeElement instanceof HTMLButtonElement) return;
  const name = TASTEN[(e.shiftKey ? "shift+" : "") + zeichen];
  if (!name || z.seite !== "schnitt") return;
  e.preventDefault();
  tu(name);
}

/** Verlässt der Nutzer das Vollbild über das System, zieht die Ansicht nach. */
export function vollbildVerfolgen(): Promise<() => void> {
  const fenster = getCurrentWindow();
  let war = false;
  return fenster.onResized(async () => {
    const ist = await fenster.isFullscreen();
    if (war && !ist) z.vollbild = false;
    war = ist;
  });
}
