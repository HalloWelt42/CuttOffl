// Störungen, die der Nutzer sehen soll. Sie verschwinden von selbst oder per Klick.

const DAUER = 15_000;
let nummer = 0;

export const meldungen = $state<{ id: number; text: string }[]>([]);

export function melden(text: string): void {
  if (meldungen.some((m) => m.text === text)) return;
  const id = ++nummer;
  meldungen.push({ id, text });
  setTimeout(() => schliessen(id), DAUER);
}

export function schliessen(id: number): void {
  const platz = meldungen.findIndex((m) => m.id === id);
  if (platz >= 0) meldungen.splice(platz, 1);
}
