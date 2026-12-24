<script lang="ts">
  import type { Projektstand } from "../vertrag/Projektstand";
  import { z } from "../lib/zustand.svelte";
  import Clipwerte from "./Clipwerte.svelte";
  import Original from "./Original.svelte";
  import Pult from "./Pult.svelte";
  import Schirm from "./Schirm.svelte";
  import Spuren from "./Spuren.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
  const video = $derived(z.original ? z.video(z.original.video) : undefined);
</script>

<main class="buehne">
  <Schirm />
  {#if !z.vollbild}
    <Clipwerte {projekt} />
    <div class="boden">
      {#if video?.stand.art === "bereit"}<Original {video} dauer={video.stand.dauer} {projekt} />{/if}
      <section class="tafel"><Pult {projekt} /><Spuren {projekt} /></section>
    </div>
  {/if}
</main>
