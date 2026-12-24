// Zeiten und Größen, wie sie überall in der App stehen. Zeiten kommen in ganzen Mikrosekunden.

export const SEKUNDE = 1_000_000;

export function zeit(mikro: number, genau = true): string {
  const einheit = genau ? 10_000 : SEKUNDE;
  const rund = Math.max(0, genau ? Math.round(mikro / einheit) : Math.floor(mikro / einheit));
  const s = genau ? Math.floor(rund / 100) : rund;
  const zwei = (n: number) => String(n).padStart(2, "0");
  const stunden = Math.floor(s / 3600);
  const minuten = Math.floor(s / 60) % 60;
  const kopf = stunden ? `${stunden}:${zwei(minuten)}` : `${minuten}`;
  return `${kopf}:${zwei(s % 60)}${genau ? "," + zwei(rund % 100) : ""}`;
}

/** Größen mit drei bis vier Ziffern: 0,85 GB, 12,40 MB, 742,0 MB */
export function groesse(bytes: number): string {
  const einheiten = ["KB", "MB", "GB", "TB"];
  let wert = bytes / 1000;
  let n = 0;
  while (wert >= 999.95 && n < einheiten.length - 1) {
    wert /= 1000;
    n += 1;
  }
  return `${wert.toFixed(wert < 99.995 ? 2 : 1).replace(".", ",")} ${einheiten[n]}`;
}

export function prozent(anteil: number): string {
  // 100 steht erst da, wenn es wirklich alles ist.
  const p = anteil >= 1 ? 100 : Math.min(99, Math.round(anteil * 100));
  return `${p} %`;
}

export function datum(sekunden: number, jetzt = new Date()): string {
  const d = new Date(sekunden * 1000);
  const tag = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const tage = Math.round((tag(jetzt) - tag(d)) / 86_400_000);
  const uhr = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  if (tage === 0) return `Heute, ${uhr}`;
  if (tage === 1) return `Gestern, ${uhr}`;
  return d.toLocaleDateString("de-DE", { day: "2-digit", month: "2-digit", year: "numeric" });
}

export const dateiname = (pfad: string) => pfad.slice(pfad.lastIndexOf("/") + 1);
export const ohneEndung = (name: string) => name.replace(/\.[^.]+$/, "");
/** Der Ordner, für Menschen: eigener Ordner als ~ */
export const kurzerPfad = (pfad: string) => pfad.replace(/^\/Users\/[^/]+/, "~");
