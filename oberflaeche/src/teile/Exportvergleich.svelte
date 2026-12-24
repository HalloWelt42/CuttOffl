<script lang="ts">
  // Original und Export nebeneinander im selben Bild, mit verschiebbarer Grenze. Gerechnet wird erst, wenn der Nutzer es
  // bestätigt: dann ein paar Sekunden an der gewählten Stelle genau so, wie es der Export täte, und die Größe dazu.
  import { onDestroy, untrack } from "svelte";
  import { zeit } from "../lib/form";
  import { bildadresse, fragen, probenadresse } from "../lib/huelle";
  import { melden } from "../lib/meldungen.svelte";
  import { z } from "../lib/zustand.svelte";
  import type { Probe } from "../vertrag/Probe";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Taste from "./Taste.svelte";

  interface Werte {
    projekt: Projektstand;
    /** Ändert er sich, sieht der Export anders aus */
    schluessel: string;
    /** Die Einstellungen stehen fest */
    bereit: boolean;
    /** Größe und Bild sind mit den Einstellungen gerechnet */
    gerechnet: () => void;
  }
  let { projekt, schluessel, bereit, gerechnet }: Werte = $props();

  // svelte-ignore state_referenced_locally
  let stelle = $state(z.lage.original || z.lage.zeit >= projekt.dauer ? projekt.dauer / 3 : z.lage.zeit);
  /** Was gerechnet ist, mit welchen Einstellungen und an welcher Stelle */
  let fertig = $state.raw<(Probe & { film: string; schluessel: string; stelle: number }) | null>(null);
  /** Die Vorschau dieser Einstellungen entsteht gerade. */
  let laeuft = $state("");
  let trenner = $state(50);
  let lupe = $state(false);
  let mitte = $state({ x: 50, y: 50 });
  let spielt = $state(false);
  let video = $state<HTMLVideoElement>();
  let breite = $state(0);
  let hoehe = $state(0);

  const gewuenscht = $derived(`${schluessel}@${stelle}`);
  const rechnet = $derived(laeuft === gewuenscht);
  /** An einer anderen Stelle zeigt das Bild gleich das Original von dort. */
  const probe = $derived(fertig?.stelle === stelle ? fertig : null);
  const passt = $derived(probe?.schluessel === schluessel);
  const ersatz = $derived.by(() => {
    const clip = projekt.clips.findLast((c) => c.ab <= stelle);
    return clip ? bildadresse(clip.video, clip.von + stelle - clip.ab) : "";
  });

  $effect(() => {
    void gewuenscht;
    spielt = false;
    // Was für andere Einstellungen noch rechnet, braucht niemand mehr.
    if (untrack(() => laeuft)) void fragen("export_probe_abbrechen");
    laeuft = "";
  });

  async function rechnen() {
    if (!bereit || rechnet) return;
    const [ziel, ab, mit] = [gewuenscht, stelle, schluessel];
    laeuft = ziel;
    try {
      const neu = await fragen<Probe | null>("export_probe", { stelle: Math.round(ab) });
      if (!neu || laeuft !== ziel) return;
      // Erst laden, dann tauschen: So blitzt beim Wechsel nichts auf.
      const bilder = ["vorher", "nachher"].map((was) => {
        const bild = new Image();
        bild.src = probenadresse(neu.id, was);
        return bild.decode();
      });
      const film = await (await fetch(probenadresse(neu.id, "film"))).blob();
      await Promise.all(bilder);
      if (laeuft !== ziel) return;
      if (fertig) URL.revokeObjectURL(fertig.film);
      fertig = { ...neu, film: URL.createObjectURL(film), schluessel: mit, stelle: ab };
      gerechnet();
    } catch (grund) {
      if (laeuft === ziel) melden(String(grund));
    } finally {
      if (laeuft === ziel) laeuft = "";
    }
  }
  onDestroy(() => fertig && URL.revokeObjectURL(fertig.film));

  /** Bildpunkt für Bildpunkt; kleine Videos wenigstens doppelt so groß wie eingepasst. */
  const lage = $derived.by(() => {
    if (!lupe || !probe) return "background-size: contain";
    const [b, h] = probe.original;
    const eingepasst = Math.min(breite, (hoehe * b) / h);
    const gross = Math.max(b / devicePixelRatio, eingepasst * 2);
    return `background-size: ${gross}px ${(gross * h) / b}px; background-position: ${mitte.x}% ${mitte.y}%`;
  });

  function ziehen(e: PointerEvent & { currentTarget: HTMLElement }) {
    if ((e.target as Element).closest("button")) return;
    if (e.type === "pointerdown") e.currentTarget.setPointerCapture(e.pointerId);
    else if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const r = e.currentTarget.getBoundingClientRect();
    trenner = Math.max(1, Math.min(99, ((e.clientX - r.left) / r.width) * 100));
  }
  function rollen(e: WheelEvent) {
    if (!lupe) return;
    e.preventDefault();
    const begrenzt = (n: number) => Math.max(0, Math.min(100, n));
    mitte = { x: begrenzt(mitte.x + (e.deltaX / breite) * 40), y: begrenzt(mitte.y + (e.deltaY / hoehe) * 40) };
  }
  function pfeile(e: KeyboardEvent) {
    const weiter = { ArrowLeft: -2, ArrowRight: 2 }[e.key];
    if (!weiter) return;
    e.preventDefault();
    trenner = Math.max(1, Math.min(99, trenner + weiter));
  }
  function abspielen() {
    spielt = !spielt;
    if (!video) return;
    if (spielt) {
      video.currentTime = 0;
      video.play().catch(() => (spielt = false));
    } else video.pause();
  }
</script>

<div
  class="vergleich bild glas"
  style:--trenner="{trenner}%"
  role="slider"
  tabindex="0"
  aria-label="Grenze zwischen Original und Export"
  aria-valuenow={Math.round(trenner)}
  title={lupe ? "Ziehen vergleicht, mit zwei Fingern rollen verschiebt den Ausschnitt" : "Ziehen vergleicht Original und Export"}
  bind:clientWidth={breite}
  bind:clientHeight={hoehe}
  onpointerdown={ziehen}
  onpointermove={ziehen}
  onwheel={rollen}
  onkeydown={pfeile}
>
  {#if probe}
    <div class="lage" style="background-image: url({probenadresse(probe.id, 'vorher')}); {lage}"></div>
    <div class="lage neu" style="background-image: url({probenadresse(probe.id, 'nachher')}); {lage}"></div>
    <!-- svelte-ignore a11y_media_has_caption -->
    <video class={["lage", { weg: !spielt }]} src={probe.film} bind:this={video} preload="auto" playsinline onended={() => (spielt = false)}></video>
  {:else if ersatz}
    <div class="lage" style="background-image: url({ersatz}); background-size: contain"></div>
  {/if}
  {#if !spielt}
    {#if probe}<b class="trenner"></b>{/if}
    <span class="fahne">Original</span>
    {#if probe && !passt}<span class="fahne rechts" title="Zeigt den Export mit den Einstellungen von vorhin">Vorherige Einstellung</span>{/if}
  {/if}
  {#if passt}<span class="fahne rechts">Export</span>{/if}
  {#if !passt && !spielt}
    <Taste
      icon={rechnet ? "spinner fa-spin" : "eye"}
      text={rechnet ? "Rechnet" : "Vorschau rechnen"}
      titel="Rechnet Bild und Größe mit diesen Einstellungen"
      gesperrt={!bereit || rechnet}
      klick={rechnen}
    />
  {/if}
</div>
<div class="reihe">
  <Taste
    icon={spielt ? "stop" : "play"}
    titel={spielt ? "Anhalten" : "Probe mit Ton abspielen, 4 Sekunden"}
    gesperrt={!passt}
    klick={abspielen}
  />
  <input
    class="schieber"
    type="range"
    min="0"
    max={Math.max(0, projekt.dauer - 1)}
    step="1"
    bind:value={stelle}
    style:--stand="{(stelle / Math.max(1, projekt.dauer)) * 100}%"
    aria-label="Stelle im Film"
    title="Stelle im Film"
  />
  <span class="zahl">{zeit(stelle, false)}</span>
  <Taste
    icon={lupe ? "magnifying-glass-minus" : "magnifying-glass-plus"}
    titel={lupe ? "Ganzes Bild" : "Bildpunkte in voller Größe"}
    gesperrt={!probe}
    klick={() => (lupe = !lupe)}
  />
</div>
