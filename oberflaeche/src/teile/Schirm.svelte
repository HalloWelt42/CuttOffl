<script lang="ts">
  // Der Platz für das Bild. Das Bild selbst zeichnet der Player darunter; hier steht nur, wo, und was ihm fehlt.
  import { prozent, zeit } from "../lib/form";
  import { fliessend } from "../lib/huelle";
  import { neuZuordnen } from "../lib/tun.svelte";
  import { z } from "../lib/zustand.svelte";
  import type { Rahmen } from "../vertrag/Rahmen";
  import Taste from "./Taste.svelte";

  const video = $derived(z.zuSehen ? z.video(z.zuSehen) : undefined);
  /** Die Form des Films gibt sein erstes Video vor. */
  const form = $derived.by(() => {
    const erstes = z.lage.original ?? z.projekt?.clips[0]?.video;
    const stand = erstes ? z.video(erstes)?.stand : undefined;
    return stand?.art === "bereit" ? stand.breite / stand.hoehe : 16 / 9;
  });

  function messen(bild: HTMLElement) {
    const nachsehen = () => {
      const r = bild.getBoundingClientRect();
      const ecke = parseFloat(getComputedStyle(bild).borderTopLeftRadius) || 0;
      const neu: Rahmen = { x: r.x, y: r.y, breite: r.width, hoehe: r.height, ecke };
      if (JSON.stringify(neu) === JSON.stringify(z.loch)) return;
      z.loch = neu;
      fliessend("rahmen", { rahmen: neu });
    };
    // Der Platz drumherum zählt mit: Wird er breiter, wandert das Bild, ohne größer zu werden.
    const beobachter = new ResizeObserver(nachsehen);
    beobachter.observe(bild);
    beobachter.observe(bild.parentElement!);
    beobachter.observe(document.documentElement);
    return () => {
      beobachter.disconnect();
      z.loch = null;
    };
  }

  let regung = $state(false);
  let uhr: ReturnType<typeof setTimeout> | undefined;
  function bewegt() {
    if (!z.vollbild) return;
    regung = true;
    clearTimeout(uhr);
    uhr = setTimeout(() => (regung = false), 2000);
  }
</script>

<svelte:window onpointermove={bewegt} />

<section class="schirm" style:cursor={z.vollbild && !regung ? "none" : undefined}>
  <div class="schau" style:--form={form} {@attach messen}>
    {#if !video}
      <div class="hinweis"><i class="fa-solid fa-film"></i><span>Noch kein Clip. Zieh ein Video ins Fenster.</span></div>
    {:else if video.stand.art === "fehlt"}
      <div class="hinweis">
        <i class="fa-solid fa-triangle-exclamation"></i><span>"{video.name}" liegt nicht mehr am alten Ort.</span>
        <Taste icon="folder-open" text="Datei zeigen" titel={video.pfad} klick={() => neuZuordnen(video.id)} />
      </div>
    {:else if video.stand.art === "fehler"}
      <div class="hinweis"><i class="fa-solid fa-triangle-exclamation"></i><span>{video.stand.meldung}</span></div>
    {:else if video.stand.art === "liest"}
      <div class="hinweis"><span>"{video.name}" wird gelesen</span></div>
    {:else if video.stand.kopie !== null}
      <div class="hinweis">
        <span>Vorschau entsteht <span class="zahl">{prozent(video.stand.kopie)}</span></span>
        <span>Schneiden geht schon.</span>
      </div>
    {/if}
    {#if z.jetzt.length}
      <div class="textflaeche"><div class="untertitel">{z.jetzt.map((u) => u.text).join("\n")}</div></div>
    {/if}
  </div>
</section>
{#if z.vollbild && regung}
  <div class="tafel vollpult">
    <Taste icon="chevron-left" titel="Ein Bild zurück (←)" tut="bild_zurueck" />
    <Taste icon={z.lage.laeuft ? "pause" : "play"} titel="Abspielen & Pause (Leertaste)" tut="spielen" mehr="breit" />
    <Taste icon="chevron-right" titel="Ein Bild vor (→)" tut="bild_vor" />
    <span class="zahl zeit">{zeit(z.lage.zeit)}</span>
    <Taste icon="compress" titel="Vollbild beenden (Esc)" tut="vollbild" />
  </div>
{/if}
