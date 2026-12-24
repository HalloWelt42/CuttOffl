<script lang="ts">
  import { untrack } from "svelte";
  import { ohneEndung, SEKUNDE, zeit } from "../lib/form";
  import { befehl, fliessend } from "../lib/huelle";
  import { einschub, neuGerechnet, zeitmarken } from "../lib/raster";
  import { filmZeigen, leiste, springeZu, zoom } from "../lib/tun.svelte";
  import { ziehen } from "../lib/ziehen";
  import { z } from "../lib/zustand.svelte";
  import type { Clipstand } from "../vertrag/Clipstand";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Film from "./Film.svelte";
  import Welle from "./Welle.svelte";

  let { projekt }: { projekt: Projektstand } = $props();

  const BILDER = 50;
  const TON = 30;
  /** Luft hinter dem letzten Clip */
  const RAND = 12;
  /** Ab so vielen Punkten ist ein Klick ein Ziehen */
  const SCHWELLE = 6;

  let band = $state<HTMLElement>();
  let breite = $state(0);
  let links = $state(0);
  /** Beim Ziehen bleibt der Maßstab stehen, sonst liefe der Schnitt unter dem Zeiger weg */
  let fest = $state<number | null>(null);
  let zug = $state<{ id: string; weg: number; platz: number; stelle: number } | null>(null);
  let zugnummer = 0;

  const rem = $derived([17, 19, 21][z.einstellungen.schrift] ?? 17);
  const passend = $derived(Math.min(400, Math.max(0.01, (breite - RAND) / Math.max(0.04, projekt.dauer / SEKUNDE))));
  const px = $derived(fest ?? z.massstab ?? passend);
  const punkte = (mikro: number) => (mikro / SEKUNDE) * px;
  const kopf = $derived(punkte(z.lage.zeit));
  const imFilm = $derived(z.lage.original === null);
  const kopiertWird = $derived((projekt.plan?.kopiert ?? 0) > 0);
  const marken = $derived(zeitmarken(projekt.dauer, px, 3.6 * rem, links, links + breite - 2.6 * rem));

  // Beim Vergrößern bleibt der Abspielkopf an seiner Stelle, wenn er zu sehen ist.
  let pxVorher = 0;
  $effect(() => {
    leiste.px = px;
    const neu = px;
    untrack(() => {
      if (band && pxVorher && pxVorher !== neu && fest === null) {
        const sekunden = z.lage.zeit / SEKUNDE;
        const vorher = sekunden * pxVorher - band.scrollLeft;
        const zuSehen = vorher >= 0 && vorher <= breite;
        band.scrollLeft = sekunden * neu - (zuSehen ? vorher : breite / 2);
      }
      pxVorher = neu;
    });
  });
  $effect(() => {
    if (band && z.lage.laeuft && imFilm && (kopf > links + breite - 20 || kopf < links)) band.scrollLeft = kopf - 80;
  });

  const hier = (x: number) => ((x - band!.getBoundingClientRect().left + band!.scrollLeft) / px) * SEKUNDE;
  const suchen = (x: number) => springeZu(Math.max(0, Math.min(projekt.dauer, hier(x))));
  /** Am Rand der Leiste läuft sie beim Ziehen mit. */
  const mitlaufen = (x: number) => {
    const r = band!.getBoundingClientRect();
    if (x > r.right - 24) band!.scrollLeft += 14;
    else if (x < r.left + 24) band!.scrollLeft -= 14;
  };

  function druecken(e: PointerEvent) {
    if (e.button !== 0) return;
    const ziel = e.target as HTMLElement;
    const id = ziel.closest<HTMLElement>("[data-clip]")?.dataset.clip;
    const clip = projekt.clips.find((c) => c.id === id);
    if (!clip) {
      void filmZeigen();
      suchen(e.clientX);
      return ziehen(e, (m) => (mitlaufen(m.clientX), suchen(m.clientX)));
    }
    z.clip = clip.id;
    const griff = ziel.dataset.griff;
    if (griff) trimmen(e, clip, griff === "von");
    else verschieben(e, clip);
  }

  function trimmen(e: PointerEvent, clip: Clipstand, anfang: boolean) {
    const name = `trimmen ${++zugnummer}`;
    fest = px;
    ziehen(
      e,
      (m) => {
        const rand = Math.round((anfang ? clip.von : clip.bis) + ((m.clientX - e.clientX) / px) * SEKUNDE);
        fliessend("clip_trimmen", { id: clip.id, von: anfang ? rand : null, bis: anfang ? null : rand, zug: name });
      },
      () => (fest = null),
    );
  }

  function verschieben(e: PointerEvent, clip: Clipstand) {
    const platzVorher = projekt.clips.findIndex((c) => c.id === clip.id);
    ziehen(
      e,
      (m) => {
        const weg = m.clientX - e.clientX;
        if (!zug && Math.abs(weg) < SCHWELLE) return;
        fest = px;
        mitlaufen(m.clientX);
        zug = { id: clip.id, weg, ...einschub(projekt.clips, clip.id, hier(m.clientX)) };
      },
      (m) => {
        if (!zug) {
          void filmZeigen();
          suchen(m.clientX);
        } else if (zug.platz !== platzVorher) void befehl("clip_verschieben", { id: clip.id, platz: zug.platz });
        zug = null;
        fest = null;
      },
    );
  }

  function rad(e: WheelEvent) {
    if (e.ctrlKey) {
      e.preventDefault();
      zoom(Math.exp(-e.deltaY * 0.01));
    } else if (!e.deltaX && band) band.scrollLeft += e.deltaY;
  }
</script>

<div class="spuren">
  <div class="spurkopf">
    <div style:height="1.5rem"></div>
    <div style:height="calc(1.6rem + {BILDER + TON + 6}px)"><i class="fa-solid fa-film"></i><span class="kurz">Video</span></div>
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="band"
    bind:this={band}
    bind:clientWidth={breite}
    onscroll={(e) => (links = e.currentTarget.scrollLeft)}
    onpointerdown={druecken}
    onwheel={rad}
  >
    <div class="inhalt" style:width="{punkte(projekt.dauer) + (z.massstab === null ? 0 : RAND)}px">
      <div class="lineal">
        {#each marken as m (m)}<span style:left="{punkte(m)}px"><b class="zahl">{zeit(m, false)}</b></span>{/each}
      </div>
      <div class="spur" style:height="calc(1.6rem + {BILDER + TON + 6}px)">
        {#each projekt.clips as c, n (c.id)}
          {const video = $derived(z.video(c.video))}
          {const ab = $derived(punkte(c.ab))}
          {const w = $derived(Math.max(2, punkte(c.bis - c.von) - 3))}
          {const zuSehen = $derived(ab < links + breite + 200 && ab + w > links - 200)}
          <div
            class={[
              "clip",
              z.farbe(c.video),
              {
                gewaehlt: c.id === z.clip,
                zieht: zug?.id === c.id,
                leer: video?.stand.art === "fehlt" || video?.stand.art === "fehler",
              },
            ]}
            data-clip={c.id}
            title="{video?.name}, {zeit(c.bis - c.von)}"
            style:left="{ab}px"
            style:width="{w}px"
            style:--ton="{TON}px"
            style:transform={zug?.id === c.id ? `translateX(${zug.weg}px)` : undefined}
          >
            {#if zuSehen}
              <div class="schild">
                <span class="punkt"></span><span class="zahl">{n + 1}</span>
                <span class="kurz dehnen">{w > 8.4 * rem ? ohneEndung(video?.name ?? "") : ""}</span>
                {#if w > 5.4 * rem}<span class="zahl">{zeit(c.bis - c.von)}</span>{/if}
              </div>
              {#if video?.stand.art === "bereit"}
                {const teil = $derived({ video: c.video, von: c.von, bis: c.bis, px, links: links - ab, rechts: links - ab + breite })}
                <Film {...teil} hoehe={BILDER} />
                <div class="ton">
                  {#if video.stand.ton}
                    <Welle {...teil} lautstaerke={c.lautstaerke} farbe="{z.einstellungen.thema} {c.id === z.clip}" />
                  {/if}
                  {#if kopiertWird}
                    {#each neuGerechnet(c) as [a, b] (a)}
                      <span class="neu" style:left="{a * 100}%" style:width="{(b - a) * 100}%"></span>
                    {/each}
                  {/if}
                </div>
              {/if}
              <span class="griff l" data-griff="von"></span><span class="griff r" data-griff="bis"></span>
            {/if}
          </div>
        {/each}
        {#if zug}<div class="einschub" style:left="{punkte(zug.stelle)}px"></div>{/if}
      </div>
      {#if projekt.clips.length}
        <div class="zeiger" style:transform="translateX({kopf}px)" hidden={!imFilm}></div>
      {/if}
    </div>
  </div>
</div>
