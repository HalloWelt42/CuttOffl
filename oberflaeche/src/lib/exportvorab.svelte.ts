// Was vor dem Export bekannt ist: ungefähre Größe, Größen der Stufen, passende Einstellungen. Die Hülle überschlägt das
// ohne zu rechnen; genau wird es erst, wenn der Nutzer die Vorschau rechnen lässt. Kommt eine neuere Anfrage, antwortet
// sie auf die alte mit nichts.

import type { Ausgabe } from "../vertrag/Ausgabe";
import type { Schaetzung } from "../vertrag/Schaetzung";
import type { Stufenname } from "../vertrag/Stufenname";
import type { Stufenstand } from "../vertrag/Stufenstand";
import { fragen } from "./huelle";
import { melden } from "./meldungen.svelte";

/** So fasst ein Zug am Regler mehrere Anfragen zusammen. */
const RUHE = 80;

const leise = async <T>(befehl: string, werte: Record<string, unknown>): Promise<T | null> => {
  try {
    return await fragen<T | null>(befehl, werte);
  } catch (grund) {
    melden(String(grund));
    return null;
  }
};

export class Exportvorab {
  schaetzung = $state.raw<Schaetzung | null>(null);
  /** Zu diesen Einstellungen gehört die Schätzung */
  geschaetzt = $state("");
  stufen = $state.raw<Partial<Record<Stufenname, Schaetzung>>>({});
  /** Einstellungen zu einer Zielgröße werden gerade gesucht */
  empfiehlt = $state(false);
  /** Zählt, wie oft gerechnet wurde; danach weiß die Hülle mehr, und alles wird neu überschlagen. */
  gerechnet = $state(0);
  #lauf = 0;

  /** Überschlägt die Wahl und die Stufen nach kurzer Ruhe; die Rückgabe sagt es wieder ab. */
  ueberschlagen(ausgabe: Ausgabe, schluessel: string, stufen: Stufenstand[]): () => void {
    let gilt = true;
    const uhr = setTimeout(async () => {
      const ausgaben = [ausgabe, ...stufen.map((s) => s.ausgabe)];
      const neu = await leise<Schaetzung[]>("export_ueberschlagen", { ausgaben });
      if (!gilt || !neu) return;
      this.schaetzung = neu[0] ?? null;
      this.geschaetzt = schluessel;
      if (stufen.length) this.stufen = Object.fromEntries(stufen.map((s, i) => [s.name, neu[i + 1]]));
    }, RUHE);
    return () => {
      gilt = false;
      clearTimeout(uhr);
    };
  }

  async empfehlen(groesse: number): Promise<Ausgabe | null> {
    const lauf = ++this.#lauf;
    this.empfiehlt = true;
    const ausgabe = await leise<Ausgabe>("export_empfehlen", { groesse });
    if (lauf !== this.#lauf) return null;
    this.empfiehlt = false;
    return ausgabe;
  }
  /** Eine laufende Suche zählt nicht mehr. */
  verwerfen(): void {
    this.#lauf += 1;
    this.empfiehlt = false;
  }
}
