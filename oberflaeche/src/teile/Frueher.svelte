<script lang="ts">
  // Projekte der früheren Fassung zum Ankreuzen. Übernommen wird in neue Projekte, am alten Ordner ändert sich nichts.
  import { SvelteSet } from "svelte/reactivity";
  import { kurzerPfad, zeit } from "../lib/form";
  import { befehl } from "../lib/huelle";
  import { gehe } from "../lib/tun.svelte";
  import { z } from "../lib/zustand.svelte";
  import type { Altprojektstand } from "../vertrag/Altprojektstand";
  import Taste from "./Taste.svelte";

  let { ordner, projekte }: { ordner: string; projekte: Altprojektstand[] } = $props();
  // svelte-ignore state_referenced_locally
  const auswahl = new SvelteSet(projekte.filter((p) => !p.schon_da).map((p) => p.id));

  const schliessen = () => (z.frueher = null);
  const wechseln = (id: string) => auswahl.delete(id) || auswahl.add(id);
  async function uebernehmen() {
    if (!auswahl.size) return;
    // Mit dem Schließen sind Ordner und Liste fort.
    const auftrag = { ordner, auswahl: [...auswahl] };
    schliessen();
    await befehl("altprojekte_uebernehmen", auftrag);
    await gehe("projekte");
  }
  function tasten(e: KeyboardEvent) {
    if (e.key === "Escape") schliessen();
    else if (e.key === "Enter" && !(document.activeElement instanceof HTMLButtonElement)) void uebernehmen();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={tasten} />

<div class="schleier">
  <div class="blatt" role="dialog" aria-label="Frühere Projekte" aria-modal="true">
    <header class="tafelkopf">
      <h2>Frühere Projekte</h2>
      <span class="dehnen kurz leise" title={ordner}>{kurzerPfad(ordner)}</span>
      <Taste art="ohne" icon="xmark" titel="Schließen (Esc)" klick={schliessen} />
    </header>
    <div class="auswahl">
      {#each projekte as p (p.id)}
        {const an = $derived(auswahl.has(p.id))}
        <button class="tafel ankreuzen" role="checkbox" aria-checked={an} disabled={p.schon_da} onclick={() => wechseln(p.id)}>
          <i class="fa-{an ? 'solid fa-square-check' : 'regular fa-square'} fa-fw"></i>
          <b class="kurz">{p.name}</b>
          <span class="zahl leise">{p.clips} {p.clips === 1 ? "Clip" : "Clips"}</span>
          <span class="zahl leise">{zeit(p.dauer, false)}</span>
          {#if p.schon_da}<span class="leise breit">Schon übernommen</span>{/if}
          {#each p.hinweise as h (h)}<span class="leise breit">{h}</span>{/each}
        </button>
      {/each}
    </div>
    <footer>
      <span class="dehnen leise">Der alte Ordner bleibt, wie er ist.</span>
      <Taste text="Abbrechen" titel="Schließen (Esc)" klick={schliessen} />
      <Taste
        icon="file-import"
        text="{auswahl.size} übernehmen"
        titel="Als Projekte anlegen (⏎)"
        gesperrt={!auswahl.size}
        klick={uebernehmen}
        mehr="haupt"
      />
    </footer>
  </div>
</div>
