import { expect, test } from "vitest";
import { datum, groesse, prozent, zeit } from "./form";

test("Zeiten", () => {
  expect(zeit(0)).toBe("0:00,00");
  expect(zeit(59_996_000)).toBe("1:00,00");
  expect(zeit(59_996_000, false)).toBe("0:59");
  expect(zeit(3_725_040_000)).toBe("1:02:05,04");
});

test("Größen bleiben unter 1000 und wechseln dann die Einheit", () => {
  expect(groesse(12_400_000)).toBe("12,40 MB");
  expect(groesse(742_000_000)).toBe("742,0 MB");
  expect(groesse(999_960_000)).toBe("1,00 GB");
  expect(groesse(99_996_000)).toBe("100,0 MB");
});

test("100 Prozent nur, wenn es alles ist", () => {
  expect(prozent(0.999)).toBe("99 %");
  expect(prozent(1)).toBe("100 %");
});

test("Heute und gestern", () => {
  const jetzt = new Date(2026, 11, 24, 0, 30);
  expect(datum(new Date(2026, 11, 24, 0, 5).getTime() / 1000, jetzt)).toBe("Heute, 00:05");
  expect(datum(new Date(2026, 11, 23, 23, 50).getTime() / 1000, jetzt)).toBe("Gestern, 23:50");
  expect(datum(new Date(2026, 11, 2, 9, 0).getTime() / 1000, jetzt)).toBe("02.12.2026");
});
