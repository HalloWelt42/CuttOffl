let laufend: AbortController | undefined;

/** Verfolgt den Zeiger, bis er losgelassen wird, auch außerhalb des Fensters. */
export function ziehen(
  beginn: PointerEvent,
  bewegt: (e: PointerEvent) => unknown,
  fertig: (e: PointerEvent) => unknown = () => {},
): void {
  const flaeche = beginn.currentTarget as HTMLElement;
  laufend?.abort();
  const ende = new AbortController();
  laufend = ende;
  flaeche.setPointerCapture(beginn.pointerId);
  const los = (e: PointerEvent) => {
    ende.abort();
    fertig(e);
  };
  flaeche.addEventListener("pointermove", bewegt, { signal: ende.signal });
  // Geht das Loslassen verloren, etwa beim Wechsel zu einer anderen App, endet doch immer der Fang des Zeigers.
  for (const art of ["pointerup", "pointercancel", "lostpointercapture"] as const)
    flaeche.addEventListener(art, los, { signal: ende.signal });
}
