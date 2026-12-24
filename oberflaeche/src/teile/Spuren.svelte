<script lang="ts">
  import { untrack } from "svelte";
  import { ohneEndung, SEKUNDE, zeit } from "../lib/form";
  import { befehl, fliessend } from "../lib/huelle";
  import { bahnen, einschub, neuGerechnet, zeitmarken } from "../lib/raster";
  import { filmZeigen, leiste, springeZu, tonAendern, zoom } from "../lib/tun.svelte";
  import { ziehen } from "../lib/ziehen";
  import { z } from "../lib/zustand.svelte";
  import type { Clipstand } from "../vertrag/Clipstand";
  import type { Filmzeilenstand } from "../vertrag/Filmzeilenstand";
  import type { Projektstand } from "../vertrag/Projektstand";
  import type { Tonstand } from "../vertrag/Tonstand";
  import Film from "./Film.svelte";
  import Taste from "./Taste.svelte";
  import Welle from "./Welle.svelte";

  let { projekt }: { projekt: Projektstand } = $props();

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

  /** In einem niedrigen Fenster geht der Platz an Bild und Liste */
  let fensterhoehe = $state(innerHeight);
  const BILDER = $derived(fensterhoehe < 800 ? 30 : 50);
  const rem = $derived([17, 19, 21][z.einstellungen.schrift] ?? 17);
  const passend = $derived(Math.min(400, Math.max(0.01, (breite - RAND) / Math.max(0.04, projekt.dauer / SEKUNDE))));
  const px = $derived(fest ?? z.massstab ?? passend);
  const punkte = (mikro: number) => (mikro / SEKUNDE) * px;
  const kopf = $derived(punkte(z.lage.zeit));
  const imFilm = $derived(z.lage.original === null);
  const kopiertWird = $derived((projekt.plan?.kopiert ?? 0) > 0);
  const marken = $derived(zeitmarken(projekt.dauer, px, 3.6 * rem, links, links + breite - 2.6 * rem));

  const texte = $derived(new Map(projekt.untertitel.map((u) => [u.id, u])));
  const zeilen = $derived(projekt.filmzeilen.filter((f) => sichtbar(punkte(f.von), punkte(f.bis - f.von))));
  const platz = $derived(bahnen(projekt.tonspur));
  /** Beim Ziehen werden es nicht weniger Bahnen, sonst spränge die Höhe unter dem Zeiger */
  let mindestens = $state(1);
  const bahnzahl = $derived(Math.max(mindestens, 1, ...[...platz.values()].map((b) => b + 1)));
  const MUSIKHOEHE = 2.1;
  /** Musik endet mit dem Film; liegt sie ganz dahinter, bleibt sie zu sehen, damit man sie zurückholen kann. */
  const tonende = (t: Tonstand) => {
    const ende = t.ab + t.bis - t.von;
    return t.ab < projekt.dauer ? Math.min(ende, projekt.dauer) : ende;
  };
  const sichtbar = (ab: number, weite: number) => ab < links + breite + 200 && ab + weite > links - 200;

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
    const griffart = ziel.dataset.griff;
    const ton = projekt.tonspur.find((t) => t.id === ziel.closest<HTMLElement>("[data-ton]")?.dataset.ton);
    if (ton) return tonZiehen(e, ton, griffart);
    const nummer = ziel.closest<HTMLElement>("[data-text]")?.dataset.text;
    const zeile = nummer === undefined ? undefined : projekt.filmzeilen[Number(nummer)];
    if (zeile) return textZiehen(e, zeile, griffart);
    const id = ziel.closest<HTMLElement>("[data-clip]")?.dataset.clip;
    const clip = projekt.clips.find((c) => c.id === id);
    if (!clip) {
      void filmZeigen();
      suchen(e.clientX);
      return ziehen(e, (m) => (mitlaufen(m.clientX), suchen(m.clientX)));
    }
    z.waehlen("clip", clip.id);
    if (griffart) trimmen(e, clip, griffart === "von");
    else verschieben(e, clip);
  }

  /** Zieht etwas, das ein Klick nur wählt und anspringt. */
  function schieben(e: PointerEvent, bewegt: (weg: number, zug: string) => void) {
    const name = `schieben ${++zugnummer}`;
    let zieht = false;
    ziehen(
      e,
      (m) => {
        const weg = m.clientX - e.clientX;
        if (!zieht && Math.abs(weg) < SCHWELLE) return;
        zieht = true;
        fest = px;
        mindestens = bahnzahl;
        bewegt(Math.round((weg / px) * SEKUNDE), name);
      },
      (m) => {
        fest = null;
        mindestens = 1;
        if (zieht) return;
        void filmZeigen();
        suchen(m.clientX);
      },
    );
  }

  function tonZiehen(e: PointerEvent, t: Tonstand, griff?: string) {
    z.waehlen("ton", t.id);
    const bis = t.von + tonende(t) - t.ab;
    schieben(e, (weg, name) =>
      tonAendern(t.id, griff === "von" ? { von: t.von + weg } : griff ? { bis: bis + weg } : { ab: t.ab + weg }, name),
    );
  }

  function textZiehen(e: PointerEvent, f: Filmzeilenstand, griff?: string) {
    z.waehlen("untertitel", f.untertitel);
    const u = texte.get(f.untertitel);
    if (!u) return;
    schieben(e, (weg, zug) => {
      const von = griff === "bis" ? null : u.von + weg;
      const bis = griff === "von" ? null : u.bis + weg;
      fliessend("untertitel_zeiten", { id: u.id, von, bis, zug });
    });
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

<svelte:window bind:innerHeight={fensterhoehe} />

<div class="spuren">
  <div class="spurkopf">
    <div style:height="1.5rem"></div>
    <div class="textspur">
      <i class="fa-solid fa-closed-captioning fa-fw"></i><span class="kurz dehnen">Untertitel</span>
    </div>
    <div style:height="calc(1.6rem + {BILDER + TON + 6}px)">
      <i class="fa-solid fa-film fa-fw"></i><span class="kurz dehnen">Video</span>
      <Taste
        art="ohne"
        icon={projekt.videoton_aus ? "volume-xmark" : "volume-high"}
        titel={projekt.videoton_aus ? "Ton der Videos einschalten" : "Ton der Videos ausschalten"}
        tut="videoton"
      />
    </div>
    <div style:height="{bahnzahl * MUSIKHOEHE}rem">
      <i class="fa-solid fa-music fa-fw"></i><span class="kurz dehnen">Musik</span>
      <Taste art="ohne" icon="plus" titel="Musik am Abspielkopf hinzufügen (⇧⌘I)" tut="musik_dazu" />
    </div>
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
      <div class="spur textspur">
        {#each zeilen as f (f.untertitel + f.clip)}
          <div
            class={["text", { gewaehlt: z.wahl?.id === f.untertitel }]}
            data-text={projekt.filmzeilen.indexOf(f)}
            title={texte.get(f.untertitel)?.text}
            style:left="{punkte(f.von)}px"
            style:width="{Math.max(4, punkte(f.bis - f.von) - 2)}px"
          >
            <span class="kurz">{texte.get(f.untertitel)?.text}</span>
            <span class="griff l" data-griff="von"></span><span class="griff r" data-griff="bis"></span>
          </div>
        {/each}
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
                    <Welle
                      {...teil}
                      ton={c.video}
                      lautstaerke={projekt.videoton_aus ? 0 : c.lautstaerke}
                      farbe="{z.einstellungen.thema} {c.id === z.clip}"
                    />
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
      <div class="spur" style:height="{bahnzahl * MUSIKHOEHE}rem">
        {#each projekt.tonspur as t (t.id)}
          {const ab = $derived(punkte(t.ab))}
          {const w = $derived(Math.max(4, punkte(tonende(t) - t.ab) - 2))}
          {const name = $derived(ohneEndung(t.name))}
          <div
            class={["lied", { gewaehlt: z.stueck?.id === t.id, leer: t.stand.art === "fehlt" || t.stand.art === "fehler" }]}
            data-ton={t.id}
            title="{t.name}, {zeit(t.bis - t.von)}"
            style:left="{ab}px"
            style:width="{w}px"
            style:top="calc({(platz.get(t.id) ?? 0) * MUSIKHOEHE}rem + 3px)"
            style:height="calc({MUSIKHOEHE}rem - 6px)"
          >
            {#if t.stand.art === "bereit" && sichtbar(ab, w)}
              <Welle
                ton={t.id}
                datei={t.pfad}
                von={t.von}
                bis={t.von + tonende(t) - t.ab}
                {px}
                links={links - ab}
                rechts={links - ab + breite}
                lautstaerke={t.lautstaerke}
                einblenden={t.einblenden}
                ausblenden={t.ausblenden}
                farbe="{z.einstellungen.thema} {z.stueck?.id === t.id}"
              />
            {/if}
            {#if w > 4 * rem}<span class="name kurz">{name}</span>{/if}
            <span class="griff l" data-griff="von"></span><span class="griff r" data-griff="bis"></span>
          </div>
        {/each}
      </div>
      {#if projekt.clips.length}
        <div class="zeiger" style:transform="translateX({kopf}px)" hidden={!imFilm}></div>
      {/if}
    </div>
  </div>
</div>
