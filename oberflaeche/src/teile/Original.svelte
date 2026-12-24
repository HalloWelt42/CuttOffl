<script lang="ts">
  // Das ganze Original mit den Stellen, die im Schnitt sind. Hier sucht man neue aus.
  import { SEKUNDE, zeit } from "../lib/form";
  import { befehl } from "../lib/huelle";
  import { ungenutzt } from "../lib/raster";
  import { clipWaehlen, springeZu } from "../lib/tun.svelte";
  import { ziehen } from "../lib/ziehen";
  import { z } from "../lib/zustand.svelte";
  import type { Projektstand } from "../vertrag/Projektstand";
  import type { Video } from "../vertrag/Video";
  import Taste from "./Taste.svelte";
  import Film from "./Film.svelte";

  let { video, dauer, projekt }: { video: Video; dauer: number; projekt: Projektstand } = $props();
  const HOEHE = 62;
  let breite = $state(0);

  const x = (mikro: number) => `${(mikro / dauer) * 100}%`;
  const clips = $derived(projekt.clips.map((c, n) => ({ ...c, nummer: n + 1 })).filter((c) => c.video === video.id));
  const marken = $derived(z.original ?? { ein: 0, aus: 0 });
  const vorn = $derived(z.lage.original === video.id);
  /** Läuft der Film, zeigt der Strich, wo er im Original gerade ist. */
  const stelle = $derived.by(() => {
    if (vorn) return z.lage.zeit;
    const c = z.unterDemKopf;
    return c?.video === video.id ? c.von + z.lage.zeit - c.ab : null;
  });
  const benutzt = $derived(clips.length);

  function druecken(e: PointerEvent) {
    if (e.button !== 0) return;
    const ziel = e.target as HTMLElement;
    const clip = ziel.closest<HTMLElement>("[data-clip]")?.dataset.clip;
    if (clip) return void clipWaehlen(clip);
    const marke = ziel.dataset.marke;
    const flaeche = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const setze = (m: PointerEvent) => {
      const t = Math.round(Math.max(0, Math.min(1, (m.clientX - flaeche.left) / flaeche.width)) * dauer);
      springeZu(t);
      if (!z.original) return;
      if (marke === "ein" && t < z.original.aus) z.original = { ...z.original, ein: t };
      if (marke === "aus" && t > z.original.ein) z.original = { ...z.original, aus: t };
    };
    if (!vorn) void befehl("original", { video: video.id });
    setze(e);
    ziehen(e, setze);
  }
</script>

<section class="tafel">
  <div class="tafelkopf {z.farbe(video.id)}">
    <span class="punkt"></span><b class="kurz" title={video.pfad}>{video.name}</b>
    <span class="leise zahl">{zeit(dauer, false)}</span>
    <Taste
      art="ohne"
      icon="trash-can"
      titel={benutzt ? `Aus dem Projekt nehmen, mit ${benutzt === 1 ? "einem Clip" : `${benutzt} Clips`}. Die Datei bleibt` : "Aus dem Projekt nehmen. Die Datei bleibt"}
      klick={() => befehl("video_entfernen", { id: video.id })}
    />
    <span class="dehnen"></span>
    <Taste icon="arrow-right-to-bracket" text="Anfang" titel="Anfang hier setzen (I)" tut="marke_ein" />
    <Taste icon="arrow-right-from-bracket" text="Ende" titel="Ende hier setzen (O)" tut="marke_aus" />
    <Taste icon="arrow-down" text="Übernehmen" titel="Markierte Stelle in den Schnitt (⏎)" tut="uebernehmen" mehr="haupt" />
    <Taste art="ohne" icon="xmark" titel="Original schließen (Esc)" tut="original_zu" />
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="ganz" style:height="{HOEHE}px" bind:clientWidth={breite} onpointerdown={druecken}>
    {#if breite}
      <Film video={video.id} von={0} bis={dauer} px={breite / (dauer / SEKUNDE)} hoehe={HOEHE} links={0} rechts={breite} />
    {/if}
    {#each ungenutzt(dauer, clips) as [a, b] (a)}<div class="weg" style:left={x(a)} style:width={x(b - a)}></div>{/each}
    {#each clips as c (c.id)}
      <div
        class={["behalten zahl", { gewaehlt: c.id === z.clip }]}
        data-clip={c.id}
        title="Clip {c.nummer}, {zeit(c.bis - c.von)}"
        style:left={x(c.von)}
        style:width={x(c.bis - c.von)}
      >
        <span>{c.nummer}</span>
      </div>
    {/each}
    {#if marken.aus > marken.ein}
      <div class="markiert zahl" style:left={x(marken.ein)} style:width={x(marken.aus - marken.ein)}>
        <b data-marke="ein"></b>{zeit(marken.aus - marken.ein)}<b data-marke="aus"></b>
      </div>
    {/if}
    {#if stelle !== null}<div class={["zeiger", { ruhig: !vorn }]} style:left={x(stelle)}></div>{/if}
  </div>
</section>
