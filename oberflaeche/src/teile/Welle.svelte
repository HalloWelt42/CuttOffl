<script lang="ts">
  // Die Lautstärke eines Stücks Video oder Musik. Gezeichnet wird nur, was zu sehen ist.
  import { SEKUNDE } from "../lib/form";
  import { pegel } from "../lib/huelle";

  interface Werte {
    /** Kennung des Videos oder Tonstücks */
    ton: string;
    /** Woran mehrere Stücke derselben Datei zu erkennen sind */
    datei?: string;
    von: number;
    bis: number;
    px: number;
    lautstaerke: number;
    einblenden?: number;
    ausblenden?: number;
    links: number;
    rechts: number;
    /** Wechselt mit Thema und Auswahl, weil die Farbe aus dem Stil kommt */
    farbe: string;
  }
  let { ton, datei = ton, von, bis, px, lautstaerke, einblenden = 0, ausblenden = 0, links, rechts, farbe }: Werte = $props();
  const JE_SEKUNDE = 50;
  const STRICH = 3;

  let werte = $state.raw<Uint8Array | null>(null);
  $effect(() => {
    let gilt = true;
    void pegel(ton, datei).then((w) => gilt && (werte = w));
    return () => (gilt = false);
  });

  const ab = $derived(Math.max(0, Math.floor(links / STRICH) * STRICH));
  const breite = $derived(Math.max(0, Math.min(((bis - von) / SEKUNDE) * px, rechts) - ab));

  function malen(flaeche: HTMLCanvasElement) {
    void farbe;
    const dichte = devicePixelRatio;
    const hoehe = flaeche.clientHeight;
    flaeche.width = Math.ceil(breite * dichte);
    flaeche.height = Math.ceil(hoehe * dichte);
    const stift = flaeche.getContext("2d");
    if (!stift || !werte) return;
    stift.scale(dichte, dichte);
    stift.fillStyle = getComputedStyle(flaeche).color;
    const anfang = von / SEKUNDE;
    const blende = (x: number) => {
      const t = ((ab + x) / px) * SEKUNDE;
      return Math.min(1, einblenden ? t / einblenden : 1, ausblenden ? Math.max(0, bis - von - t) / ausblenden : 1);
    };
    for (let x = 0; x < breite; x += STRICH) {
      const a = Math.floor((anfang + (ab + x) / px) * JE_SEKUNDE);
      const b = Math.max(a + 1, Math.ceil((anfang + (ab + x + STRICH) / px) * JE_SEKUNDE));
      let hoechster = 0;
      for (let k = a; k < b; k += 1) hoechster = Math.max(hoechster, werte[k] ?? 0);
      const strich = Math.max(1, Math.min(1, (hoechster / 255) * (lautstaerke / 100) * blende(x)) * (hoehe - 4));
      stift.fillRect(x, (hoehe - strich) / 2, STRICH - 1, strich);
    }
  }
</script>

<canvas {@attach malen} style:left="{ab}px" style:width="{breite}px"></canvas>
