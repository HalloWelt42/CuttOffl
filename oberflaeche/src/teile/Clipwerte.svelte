<script lang="ts">
  import { prozent, zeit } from "../lib/form";
  import { befehl, fliessend } from "../lib/huelle";
  import { z } from "../lib/zustand.svelte";
  import type { Clipstand } from "../vertrag/Clipstand";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Kennzahl from "./Kennzahl.svelte";
  import Taste from "./Taste.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
  const clip = $derived(z.gewaehlt);
  const nummer = $derived(projekt.clips.findIndex((c) => c.id === clip?.id) + 1);
  const video = $derived(clip ? z.video(clip.video) : undefined);
  const hatTon = $derived(video?.stand.art === "bereit" && video.stand.ton);
  const KOPIERT = "So viel kommt unverändert aus dem Original. Nur an den Schnitten wird neu gerechnet, dort ist der Clip schraffiert";

  const anteil = (c: Clipstand) => c.kopiert.reduce((s, [a, b]) => s + b - a, 0) / (c.bis - c.von);
  /** Ein Zug am Regler ist ein Schritt beim Widerrufen. */
  let zug = 0;
  const laut = (c: Clipstand, prozent: number) =>
    fliessend("clip_lautstaerke", { id: c.id, prozent, zug: `laut ${c.id} ${zug}` });
</script>

{#snippet rand(c: Clipstand, anfang: boolean)}
  {const name = $derived(anfang ? "Anfang" : "Ende")}
  {const bild = $derived((vor: boolean) => befehl("clip_bild", { id: c.id, anfang, vor }))}
  <div class="wert">
    <span>{name}</span>
    <div class="zaehler mulde zahl">
      <Taste icon="chevron-left" titel="{name} ein Bild früher" klick={() => bild(false)} />
      <span>{zeit(anfang ? c.von : c.bis)}</span>
      <Taste icon="chevron-right" titel="{name} ein Bild später" klick={() => bild(true)} />
    </div>
  </div>
{/snippet}

<section class="tafel neben">
  <div class="tafelkopf {clip ? z.farbe(clip.video) : ''}">
    {#if clip}
      <b>Clip <span class="zahl">{nummer}</span></b><span class="dehnen"></span>
      <span class="punkt"></span><span class="leise kurz">{video?.name}</span>
    {:else}<b>Film</b>{/if}
  </div>
  <div class="rollen werte">
    {#if clip}
      {@render rand(clip, true)}
      {@render rand(clip, false)}
      {#if hatTon}
        <div class="wert">
          <span>Ton</span>
          <div class="reihe">
            <input
              class="schieber"
              type="range"
              min="0"
              max="200"
              value={clip.lautstaerke}
              style:--stand="{clip.lautstaerke / 2}%"
              aria-label="Lautstärke"
              title="Lautstärke, Doppelklick für 100 %"
              onpointerdown={() => (zug += 1)}
              oninput={(e) => laut(clip, e.currentTarget.valueAsNumber)}
              ondblclick={() => laut(clip, 100)}
            />
            <span class="zahl prozentwert">{clip.lautstaerke} %</span>
          </div>
        </div>
      {/if}
      <div class="kennzahlen">
        <Kennzahl name="Länge" wert={zeit(clip.bis - clip.von)} />
        <Kennzahl name="Kopiert" wert={prozent(anteil(clip))} titel={KOPIERT} />
      </div>
    {:else}
      <div class="kennzahlen">
        <Kennzahl name="Länge" wert={zeit(projekt.dauer)} />
        <Kennzahl name="Clips" wert={String(projekt.clips.length)} />
      </div>
    {/if}
  </div>
</section>
