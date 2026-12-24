// Der Weg zur Hülle. Was etwas ändert, geht in einer Reihe hintereinander, damit nichts überholt.

import { invoke } from "@tauri-apps/api/core";
import { melden } from "./meldungen.svelte";

let reihe: Promise<unknown> = Promise.resolve();
const wartend = new Map<string, Record<string, unknown>>();

/** Fragt ab, ohne auf die Reihe zu warten. */
export const fragen = <T>(befehl: string, werte?: Record<string, unknown>) => invoke<T>(befehl, werte);

/** Ändert etwas. Scheitert es, steht der Grund als Meldung da und das Ergebnis ist `undefined`. */
export function befehl<T = void>(name: string, werte?: Record<string, unknown>): Promise<T | undefined> {
  const lauf = reihe.then(() => invoke<T>(name, werte)).catch((grund: unknown) => {
    melden(String(grund));
    return undefined;
  });
  reihe = lauf;
  return lauf;
}

/** Für Ziehen und Regler: Kommt Neues, bevor das Letzte abgeschickt ist, zählt nur das Neue. */
export function fliessend(name: string, werte: Record<string, unknown>): Promise<unknown> {
  const wartet = wartend.has(name);
  wartend.set(name, werte);
  if (wartet) return reihe;
  reihe = reihe.then(async () => {
    const neueste = wartend.get(name);
    wartend.delete(name);
    await invoke(name, neueste).catch((grund: unknown) => melden(String(grund)));
  });
  return reihe;
}

const ADRESSE = "cuttoffl://localhost";
/** Ein Bild zu dieser Zeit oder eines höchstens `spielraum` davor, wenn das schneller geht. */
export const bildadresse = (video: string, mikro: number, spielraum = 0) =>
  `${ADRESSE}/bild/${video}/${Math.round(mikro)}/${Math.round(spielraum)}`;
/** Eine gerechnete Probe des Exports: "vorher", "nachher" oder "film" */
export const probenadresse = (probe: string, was: string) => `${ADRESSE}/probe/${probe}/${was}`;
export const titeladresse = (projekt: string, stand: number) => `${ADRESSE}/titel/${projekt}?${stand}`;

const pegelLager = new Map<string, Promise<Uint8Array | null>>();

/** Die Lautstärke eines Videos oder Tonstücks, 50 Werte je Sekunde. Stücke derselben Datei teilen sich eine. */
export function pegel(id: string, datei = id): Promise<Uint8Array | null> {
  let p = pegelLager.get(datei);
  if (!p) {
    p = fetch(`${ADRESSE}/pegel/${id}`)
      .then(async (a) => (a.ok ? new Uint8Array(await a.arrayBuffer()) : null))
      .catch(() => null);
    pegelLager.set(datei, p);
    void p.then((werte) => werte ?? pegelLager.delete(datei));
  }
  return p;
}
