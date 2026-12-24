<script lang="ts">
  // Der Hintergrund des Fensters mit einem Loch, durch das das Bild des Players zu sehen ist.
  import { z } from "../lib/zustand.svelte";

  let breite = $state(0);
  let hoehe = $state(0);

  const form = $derived.by(() => {
    const l = z.loch;
    if (!l || !breite) return "none";
    const { x, y, ecke: e } = l;
    const [r, u] = [x + l.breite, y + l.hoehe];
    const bogen = (zuX: number, zuY: number) => `A${e} ${e} 0 0 1 ${zuX} ${zuY}`;
    const loch =
      `M${x + e} ${y}H${r - e}${bogen(r, y + e)}V${u - e}${bogen(r - e, u)}` +
      `H${x + e}${bogen(x, u - e)}V${y + e}${bogen(x + e, y)}Z`;
    return `path(evenodd, "M0 0H${breite}V${hoehe}H0Z${loch}")`;
  });
</script>

<div class="grund" bind:clientWidth={breite} bind:clientHeight={hoehe} style:clip-path={form}></div>
