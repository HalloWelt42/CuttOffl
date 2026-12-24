<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { MediaQuery } from "svelte/reactivity";
  import { fragen } from "./lib/huelle";
  import { listen } from "@tauri-apps/api/event";
  import { ablegen, ausDemMenue, menuestand, taste, vollbildVerfolgen } from "./lib/tun.svelte";
  import { z } from "./lib/zustand.svelte";
  import Einstellungen from "./teile/Einstellungen.svelte";
  import Exportblatt from "./teile/Exportblatt.svelte";
  import Exporte from "./teile/Exporte.svelte";
  import Frueher from "./teile/Frueher.svelte";
  import Fuss from "./teile/Fuss.svelte";
  import Grund from "./teile/Grund.svelte";
  import Hilfe from "./teile/Hilfe.svelte";
  import Kopf from "./teile/Kopf.svelte";
  import Meldungen from "./teile/Meldungen.svelte";
  import Projekte from "./teile/Projekte.svelte";
  import Schnitt from "./teile/Schnitt.svelte";
  import Seitenleiste from "./teile/Seitenleiste.svelte";

  let ziehend = $state(false);
  const nacht = new MediaQuery("(prefers-color-scheme: dark)");

  $effect(() => {
    const { thema, schrift } = z.einstellungen;
    const dunkel = thema === "dunkel" || (thema === "system" && nacht.current);
    document.documentElement.dataset.look = dunkel ? "hifi-dunkel" : "hifi-hell";
    document.documentElement.dataset.schrift = String(schrift);
  });

  let gemeldet = "";
  $effect(() => {
    const stand = menuestand();
    const text = JSON.stringify(stand);
    if (!z.bereit || text === gemeldet) return;
    gemeldet = text;
    void fragen("menue_stand", stand);
  });

  $effect(() => {
    const ende = [
      listen<string>("menue", (e) => ausDemMenue(e.payload)),
      vollbildVerfolgen(),
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        ziehend = payload.type === "enter" || payload.type === "over";
        if (payload.type === "drop") void ablegen(payload.paths);
      }),
    ];
    return () => ende.forEach((e) => void e.then((f) => f()));
  });
</script>

<svelte:window onkeydown={taste} oncontextmenu={(e) => e.preventDefault()} />

<div class={["fenster", { schmal: z.einstellungen.schmal, voll: z.vollbild }]}>
  <Grund />
  {#if z.bereit}
    {#if !z.vollbild}
      <Kopf />
      <Seitenleiste />
    {/if}
    {#if z.seite === "schnitt" && z.projekt}
      <Schnitt projekt={z.projekt} />
    {:else if z.seite === "exporte"}
      <Exporte />
    {:else if z.seite === "einstellungen"}
      <Einstellungen />
    {:else if z.seite === "hilfe"}
      <Hilfe />
    {:else}
      <Projekte {ziehend} />
    {/if}
    {#if !z.vollbild}<Fuss />{/if}
    {#if z.exportblatt && z.projekt}<Exportblatt projekt={z.projekt} />{/if}
    {#if z.frueher}<Frueher {...z.frueher} />{/if}
    {#if ziehend && z.seite === "schnitt" && z.projekt}<div class="ziehziel">Ins Projekt aufnehmen</div>{/if}
  {/if}
  <Meldungen />
</div>
