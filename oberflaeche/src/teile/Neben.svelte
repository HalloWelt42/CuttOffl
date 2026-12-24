<script lang="ts">
  // Rechts neben dem Bild: das Gewählte mit seinen Werten, oder die Untertitel.
  import { z } from "../lib/zustand.svelte";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Clipwerte from "./Clipwerte.svelte";
  import Tonwerte from "./Tonwerte.svelte";
  import Untertitel from "./Untertitel.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
</script>

<section class="tafel neben">
  <div class="tafelkopf tabs">
    <button aria-pressed={z.reiter === "clip"} onclick={() => (z.reiter = "clip")}>
      <i class="fa-solid fa-{z.stueck ? 'music' : 'film'}"></i>{z.stueck ? "Musik" : "Clip"}
    </button>
    <button aria-pressed={z.reiter === "untertitel"} onclick={() => (z.reiter = "untertitel")}>
      <i class="fa-solid fa-closed-captioning"></i>Untertitel
    </button>
  </div>
  {#if z.reiter === "untertitel"}
    <Untertitel />
  {:else if z.stueck}
    <Tonwerte stueck={z.stueck} />
  {:else}
    <Clipwerte {projekt} />
  {/if}
</section>
