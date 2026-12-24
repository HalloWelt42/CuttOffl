import { expect, test } from "vitest";
import { bahnen, bilderreihe, einschub, neuGerechnet, ungenutzt, zeitmarken } from "./raster";

const S = 1_000_000;

test("Bilder füllen den Ausschnitt und bleiben beim Ziehen am Anfang dieselben", () => {
  const a = { von: 10 * S, bis: 30 * S, px: 50, breite: 89, links: 0, rechts: 1000 };
  const reihe = bilderreihe(a);
  expect(reihe[0]!.links).toBeLessThanOrEqual(0);
  const letztes = reihe.at(-1)!;
  expect(letztes.links + letztes.breite).toBeGreaterThanOrEqual(1000);
  const zeiten = new Set(reihe.map((b) => b.zeit));
  const gezogen = bilderreihe({ ...a, von: 11 * S });
  expect(gezogen.slice(1).every((b) => zeiten.has(b.zeit))).toBe(true);
});

test("nur Sichtbares wird geladen", () => {
  const lang = { von: 0, bis: 7200 * S, px: 100, breite: 89, links: 300_000, rechts: 301_400 };
  expect(bilderreihe(lang).length).toBeLessThan(25);
});

test("Zeitmarken halten Abstand", () => {
  expect(zeitmarken(10 * S, 10, 60, 0, 500)).toEqual([0, 10 * S]);
  expect(zeitmarken(100 * S, 100, 60, 1000, 1200)).toEqual([10 * S, 11 * S, 12 * S]);
});

test("ein Clip fällt dahin, wo mehr als die Hälfte des Nachbarn hinter ihm liegt", () => {
  const clips = [
    { id: "a", von: 0, bis: 4 * S },
    { id: "b", von: 0, bis: 4 * S },
    { id: "c", von: 0, bis: 4 * S },
  ];
  expect(einschub(clips, "a", 5 * S)).toEqual({ platz: 0, stelle: 0 });
  expect(einschub(clips, "a", 7 * S)).toEqual({ platz: 1, stelle: 8 * S });
  expect(einschub(clips, "c", 1 * S)).toEqual({ platz: 0, stelle: 0 });
  expect(einschub(clips, "b", 11 * S)).toEqual({ platz: 2, stelle: 12 * S });
});

test("Lücken", () => {
  expect(neuGerechnet({ von: 0, bis: 10, kopiert: [[2, 8]] })).toEqual([[0, 0.2], [0.8, 1]]);
  expect(neuGerechnet({ von: 0, bis: 10, kopiert: [[0, 10]] })).toEqual([]);
  expect(neuGerechnet({ von: 0, bis: 10, kopiert: [] })).toEqual([[0, 1]]);
  expect(ungenutzt(10, [{ von: 4, bis: 6 }, { von: 1, bis: 5 }])).toEqual([[0, 1], [6, 10]]);
});

test("überlappende Stücke der Tonspur liegen untereinander", () => {
  const s = (id: string, ab: number, laenge: number) => ({ id, ab, von: 5, bis: 5 + laenge });
  expect([...bahnen([s("b", 5, 5), s("a", 0, 5), s("c", 3, 4)])]).toEqual([["a", 0], ["c", 1], ["b", 0]]);
});
