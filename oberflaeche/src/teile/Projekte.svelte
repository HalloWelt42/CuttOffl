<script lang="ts">
  import logo from "../logo.svg";
  import { datum, kurzerPfad, zeit } from "../lib/form";
  import { befehl, titeladresse } from "../lib/huelle";
  import { projekteLesen, z } from "../lib/zustand.svelte";
  import type { Projekteintrag } from "../vertrag/Projekteintrag";
  import Halten from "./Halten.svelte";
  import Taste from "./Taste.svelte";

  let { ziehend }: { ziehend: boolean } = $props();
  /** Bei diesem Projekt steht gerade, was das Entfernen bedeutet. */
  let entfernt = $state<string | null>(null);

  async function oeffnen(p: Projekteintrag) {
    await befehl("projekt_oeffnen", { id: p.id });
    if (z.projekt?.id === p.id) z.seite = "schnitt";
  }
  async function entfernen(p: Projekteintrag) {
    await befehl("projekt_entfernen", { id: p.id });
    entfernt = null;
    await projekteLesen();
  }
</script>

<main class="start">
  <div class="oben"><h1>Projekte</h1></div>
  <div class={["ablage mulde", { ziel: ziehend }]}>
    <img src={logo} alt="" draggable="false" />
    <div>
      <h2>Video hierher ziehen</h2>
      <span class="leise">Originale bleiben, wo sie sind, und werden nie verändert.</span>
    </div>
    <Taste icon="folder-open" text="Video öffnen" titel="Neues Projekt mit diesen Videos (⌘O)" tut="oeffnen" mehr="haupt" />
  </div>
  <div class="projekte">
    {#each z.projekte as p (p.id)}
      <article class="projekt">
        <button class="oeffnen" title="{p.name} öffnen" onclick={() => oeffnen(p)}>
          <div class="bild glas">
            {#if p.dauer > 0}
              <img class="bild" src={titeladresse(p.id, p.geaendert)} alt="" onerror={(e) => ((e.currentTarget as HTMLElement).style.visibility = "hidden")} />
            {/if}
            <span class="dauer zahl">{zeit(p.dauer, false)}</span>
          </div>
        </button>
        <div class="unterzeile">
          <b class="kurz dehnen">{p.name}</b>
          <Taste art="ohne" icon="trash-can" titel="Projekt entfernen" klick={() => (entfernt = entfernt === p.id ? null : p.id)} />
        </div>
        <span class="leise zahl">{datum(p.geaendert)}</span>
        <span class="platz">
          {#if p.fehlen}
            <span class="fehlt" title="Nicht mehr am alten Ort. Nach dem Öffnen kannst du die Datei zeigen">
              <i class="fa-solid fa-triangle-exclamation"></i>{p.fehlen === 1 ? "1 Video fehlt" : `${p.fehlen} Videos fehlen`}
            </span>
          {/if}
        </span>
        {#if entfernt === p.id}
          <div class="folge mulde">
            <span>Diese Projektdatei kommt in den Papierkorb. Videos und fertige Exporte bleiben.</span>
            <span class="leise">{kurzerPfad(p.datei)}</span>
            <Halten icon="trash-can" text="Halten zum Entfernen" titel="Eine Sekunde halten" fertig={() => entfernen(p)} />
          </div>
        {/if}
      </article>
    {/each}
  </div>
</main>
