<script lang="ts">
  import logo from "../logo.svg";
  import { befehl } from "../lib/huelle";
  import { einstellen } from "../lib/tun.svelte";
  import { z } from "../lib/zustand.svelte";
  import type { Thema } from "../vertrag/Thema";
  import Taste from "./Taste.svelte";

  let schreibt = $state(false);
  const MODUS: Record<Thema, { icon: string; titel: string; danach: Thema }> = {
    dunkel: { icon: "moon", titel: "Dunkel", danach: "hell" },
    hell: { icon: "sun", titel: "Hell", danach: "system" },
    system: { icon: "display", titel: "Wie das System", danach: "dunkel" },
  };
  const modus = $derived(MODUS[z.einstellungen.thema]);
  const schnitt = $derived(z.seite === "schnitt" ? z.projekt : null);

  function fertig(e: Event & { currentTarget: HTMLInputElement }) {
    if (!schreibt || !schnitt) return;
    schreibt = false;
    void befehl("projekt_umbenennen", { id: schnitt.id, name: e.currentTarget.value });
  }
  function tasten(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key === "Enter") fertig(e);
    if (e.key === "Escape") schreibt = false;
    e.stopPropagation();
  }
</script>

<header class="kopf" data-tauri-drag-region>
  <div class="reihe" data-tauri-drag-region>
    <Taste art="ohne" icon="bars" titel="Seitenleiste schmal & breit" tut="schmal" />
    <div class="marke" data-tauri-drag-region><img src={logo} alt="" draggable="false" /><span>CuttOffl</span></div>
  </div>
  <div class="titel kurz" data-tauri-drag-region>
    {#if schnitt && schreibt}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="eingabe mulde"
        type="text"
        value={schnitt.name}
        autofocus
        aria-label="Name des Projekts"
        onfocus={(e) => e.currentTarget.select()}
        onblur={fertig}
        onkeydown={tasten}
      />
    {:else if schnitt}
      <button class="titelknopf kurz" title="Projekt umbenennen" onclick={() => (schreibt = true)}>{schnitt.name}</button>
    {/if}
  </div>
  <div class="reihe rechts" data-tauri-drag-region>
    {#if schnitt}
      <Taste icon="rotate-left" titel="Widerrufen (⌘Z)" tut="zurueck" />
      <Taste icon="rotate-right" titel="Wiederholen (⇧⌘Z)" tut="vor" />
    {/if}
    <Taste text="A-" titel="Schrift kleiner (⌥⌘-)" tut="schrift_kleiner" />
    <Taste text="A+" titel="Schrift größer (⌥⌘+)" tut="schrift_groesser" />
    <Taste icon={modus.icon} titel={modus.titel} klick={() => einstellen({ thema: modus.danach })} />
    {#if schnitt}
      <Taste icon="file-export" text="Export" titel="Als neue Videodatei speichern (⌘E)" tut="export" mehr="haupt" />
    {/if}
  </div>
</header>
