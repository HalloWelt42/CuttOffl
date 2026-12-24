<script lang="ts">
  import { prozent, zeit } from "../lib/form";
  import { befehl, fliessend } from "../lib/huelle";
  import { z } from "../lib/zustand.svelte";
  import type { Clipstand } from "../vertrag/Clipstand";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Kennzahl from "./Kennzahl.svelte";
  import Regler from "./Regler.svelte";
  import Taste from "./Taste.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
  const clip = $derived(z.gewaehlt);
  const nummer = $derived(projekt.clips.findIndex((c) => c.id === clip?.id) + 1);
  const video = $derived(clip ? z.video(clip.video) : undefined);
  const hatTon = $derived(video?.stand.art === "bereit" && video.stand.ton);
  const KOPIERT = "So viel kommt unverändert aus dem Original. Nur an den Schnitten wird neu gerechnet, dort ist der Clip schraffiert";

  const anteil = (c: Clipstand) => c.kopiert.reduce((s, [a, b]) => s + b - a, 0) / (c.bis - c.von);
  const laut = (c: Clipstand, prozent: number, zug: number) =>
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

<div class="rollen werte">
    {#if clip}
      <div class="wer {z.farbe(clip.video)}">
        <b>Clip <span class="zahl">{nummer}</span></b><span class="dehnen"></span>
        <span class="punkt"></span><span class="leise kurz" title={video?.pfad}>{video?.name}</span>
      </div>
      {@render rand(clip, true)}
      {@render rand(clip, false)}
      {#if hatTon}
        <Regler
          name="Ton"
          titel="Lautstärke"
          wert={clip.lautstaerke}
          text="{clip.lautstaerke} %"
          hoechstens={200}
          vorgabe={100}
          setzen={(prozent, zug) => laut(clip, prozent, zug)}
        />
      {/if}
      <div class="kennzahlen">
        <Kennzahl name="Länge" wert={zeit(clip.bis - clip.von)} />
        <Kennzahl name="Kopiert" wert={prozent(anteil(clip))} titel={KOPIERT} />
      </div>
    {:else}
      <div class="wer"><b>Film</b></div>
      <div class="kennzahlen">
        <Kennzahl name="Länge" wert={zeit(projekt.dauer)} />
        <Kennzahl name="Clips" wert={String(projekt.clips.length)} />
      </div>
    {/if}
</div>
