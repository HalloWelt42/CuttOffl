<script lang="ts">
  import { ohneEndung, prozent, zeit } from "../lib/form";
  import { bildadresse } from "../lib/huelle";
  import { anfuegen, gehe, neuZuordnen, originalZeigen, tu } from "../lib/tun.svelte";
  import { z, type Seite } from "../lib/zustand.svelte";
  import type { Video } from "../vertrag/Video";
  import Taste from "./Taste.svelte";

  const laufend = $derived(z.exporte.auftraege.filter((a) => a.stand.art === "laeuft" || a.stand.art === "wartet").length);

  const klicken = (v: Video) => {
    if (z.seite !== "schnitt") void gehe("schnitt");
    if (v.stand.art === "bereit") void originalZeigen(v.id);
    else if (v.stand.art !== "liest") void neuZuordnen(v.id);
  };
  const angabe = (v: Video) => {
    const s = v.stand;
    if (s.art === "liest") return "Wird gelesen";
    if (s.art === "fehlt") return "Datei fehlt";
    if (s.art === "fehler") return "Nicht lesbar";
    return s.kopie === null ? zeit(s.dauer, false) : `Vorschau ${prozent(s.kopie)}`;
  };
  const titel = (v: Video) => {
    const s = v.stand;
    if (s.art === "fehlt") return `${v.pfad} liegt nicht mehr dort. Klicken, um die Datei zu zeigen`;
    if (s.art === "fehler") return s.meldung;
    if (s.art === "bereit" && s.kopie !== null)
      return `${v.name}: Der Mac spielt dieses Format nicht, deshalb entsteht gerade eine Kopie für die Vorschau. Exportiert wird aus dem Original`;
    return `${v.name}: Original zeigen und Stellen aussuchen`;
  };
</script>

{#snippet zeile(seite: Seite, icon: string, name: string, farbe = "", zahl = 0)}
  {const an = $derived(z.seite === seite)}
  <button class="punktzeile" aria-current={an} title={name} onclick={() => gehe(seite)}>
    <i class="fa-solid fa-{icon} fa-fw" style:color={an ? "var(--tv-akzent)" : farbe}></i>
    <span class="wort dehnen kurz">{name}</span>
    {#if zahl}<span class="anzahl zahl">{zahl}</span>{/if}
  </button>
{/snippet}

<nav class="seite">
  {@render zeile("projekte", "clapperboard", "Projekte", "", z.projekte.length)}
  {#if z.projekt}{@render zeile("schnitt", "scissors", "Schnitt")}{/if}
  {@render zeile("exporte", "file-export", "Exporte", "var(--tv-symbol-gelb)", laufend)}
  {#if z.projekt}
    <div class="etikett">Videos</div>
    {#each z.projekt.videos as v (v.id)}
      <div class="video {z.farbe(v.id)}" aria-current={z.original?.video === v.id}>
        <button class="videoknopf" title={titel(v)} onclick={() => klicken(v)}>
          <span class="bild">
            {#if v.stand.art === "bereit"}<img class="bild" src={bildadresse(v.id, v.stand.dauer / 2, v.stand.dauer / 2)} alt="" />{/if}
          </span>
          <span class="kurz angaben">
            <b><span class="punkt"></span><span class="kurz">{ohneEndung(v.name)}</span></b>
            <span class={["leise zahl", { schlecht: v.stand.art === "fehlt" || v.stand.art === "fehler" }]}>{angabe(v)}</span>
          </span>
        </button>
        {#if v.stand.art === "bereit"}
          <Taste art="ohne" icon="plus" titel="Ganzes Video hinten anfügen" klick={() => anfuegen(v.id)} />
        {:else if v.stand.art !== "liest"}
          <Taste art="ohne" icon="folder-open" titel="Datei zeigen" klick={() => neuZuordnen(v.id)} />
        {/if}
      </div>
    {/each}
    <button class="punktzeile" title="Video hinzufügen (⌘I)" onclick={() => tu("video_dazu")}>
      <i class="fa-solid fa-plus fa-fw"></i><span class="wort dehnen kurz">Video hinzufügen</span>
    </button>
  {/if}
  <div class="etikett">System</div>
  {@render zeile("einstellungen", "gear", "Einstellungen")}
  {@render zeile("hilfe", "circle-question", "Hilfe")}
  <div class="unten">© HalloWelt42 · <span class="zahl">{z.fassung}</span></div>
</nav>
