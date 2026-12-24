<script lang="ts">
  // Vorschaubilder eines Stücks Video nebeneinander, nur so viele, wie zu sehen sind. Sie sitzen auf festen Zeiten des
  // Videos; so bleiben beim Ziehen am Rand dieselben Bilder stehen.
  import { bildadresse } from "../lib/huelle";
  import { bilderreihe } from "../lib/raster";

  interface Werte {
    video: string;
    von: number;
    bis: number;
    /** Punkte je Sekunde */
    px: number;
    hoehe: number;
    /** Der sichtbare Ausschnitt, in Punkten ab dem linken Rand */
    links: number;
    rechts: number;
  }
  let { video, von, bis, px, hoehe, links, rechts }: Werte = $props();
  const bilder = $derived(bilderreihe({ von, bis, px, breite: (hoehe * 16) / 9, links, rechts }));
</script>

<div class="film">
  {#each bilder as b (b.zeit)}
    <img src={bildadresse(video, b.zeit, b.spielraum)} alt="" draggable="false" style:left="{b.links}px" style:width="{b.breite}px" />
  {/each}
</div>
