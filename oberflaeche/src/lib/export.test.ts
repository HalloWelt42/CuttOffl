import { describe, expect, it } from "vitest";
import type { Ausgabe } from "../vertrag/Ausgabe";
import { artVon, erstesZiel, istStufe, ratenname, urteil, zielLesen, zielText } from "./export";

const ausgabe: Ausgabe = {
  video: "wie_quelle",
  behaelter: "mp4",
  hoehe: null,
  bildrate: null,
  qualitaet: { guete: 75 },
  ton: "original",
  ton_datenrate: 192,
  mono: false,
  untertitel: "ohne",
};

describe("Export", () => {
  it("erkennt die gewählte Art", () => {
    expect(artVon(ausgabe)).toBe("original");
    expect(artVon({ ...ausgabe, hoehe: 720 })).toBe("stufe");
    expect(artVon({ ...ausgabe, video: "hevc" })).toBe("stufe");
    expect(artVon({ ...ausgabe, video: "hevc", qualitaet: { groesse: 25e6 } })).toBe("ziel");
  });
  it("vergleicht mit einer Stufe ohne Codec und stummen Ton", () => {
    const a: Ausgabe = { ...ausgabe, video: "hevc", hoehe: 720, qualitaet: { guete: 45 }, ton_datenrate: 96 };
    const stufe = { name: "kompakt" as const, aufloesung: { name: 720, hoehe: 720 }, bildrate: { bilder: 30, wahl: null }, ausgabe: a };
    expect(istStufe({ ...a, video: "h264" }, stufe)).toBe(true);
    expect(istStufe({ ...a, mono: true }, stufe)).toBe(false);
    expect(istStufe({ ...a, mono: true, ton: "ohne" }, stufe)).toBe(true);
    expect(istStufe({ ...a, qualitaet: { groesse: 1e6 } }, stufe)).toBe(false);
  });
  it("liest Größen, wie man sie tippt", () => {
    expect(zielLesen(" 9,5 ")).toBe(9_500_000);
    expect(zielLesen("0")).toBeNull();
    expect(zielLesen("")).toBeNull();
    expect(zielLesen("viel")).toBeNull();
    expect(zielText(9_500_000)).toBe("9,5");
  });
  it("schlägt nie mehr als das Original vor", () => {
    expect(erstesZiel(742e6)).toBe(25e6);
    expect(erstesZiel(15e6)).toBe(10e6);
    expect(erstesZiel(4e6)).toBe(2e6);
  });
  it("nennt krumme Raten, wie man sie kennt", () => {
    expect([59.94, 29.97, 12.5, 14.985].map((bilder) => ratenname({ bilder, wahl: null }))).toEqual(["60", "30", "12,5", "15"]);
  });
  it("urteilt nach Güte", () => {
    expect(urteil(60, false).farbe).toBe("gut");
    expect(urteil(60, true).farbe).toBe("schlecht");
    expect(urteil(30, false).text).toContain("Weich");
  });
});
