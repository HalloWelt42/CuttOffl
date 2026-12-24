<script lang="ts">
  // Die Fläche oben im Exportfenster: was kopiert wird, die Liste der Stufen oder die Zielgröße. Sie ist immer gleich hoch.
  import { aufloesungsname, MB, ratenname, STUFENNAMEN, urteil, ZIELE, zielLesen, zielText, type Art } from "../lib/export";
  import { groesse, prozent } from "../lib/form";
  import type { Planstand } from "../vertrag/Planstand";
  import type { Schaetzung } from "../vertrag/Schaetzung";
  import type { Stufenname } from "../vertrag/Stufenname";
  import type { Stufenstand } from "../vertrag/Stufenstand";
  import Schiene from "./Schiene.svelte";

  interface Werte {
    art: Art;
    plan: Planstand | null;
    ziel: number | null;
    guete: number | null;
    groessen: Partial<Record<Stufenname, Schaetzung>>;
    gewaehlt: (s: Stufenstand) => boolean;
    sucht: boolean;
    /** Güte und Größe sind nur überschlagen */
    geschaetzt: boolean;
    zuKlein: boolean;
    /** Kleiner wird die Datei mit diesen Einstellungen nicht */
    mindestens: number;
    /** Auflösung, Bildrate und Ton stehen so, wie die Suche sie gewählt hat */
    passend: boolean;
    stufe: (s: Stufenstand) => unknown;
    zielSuchen: (bytes: number) => unknown;
  }
  let { art, plan, ziel, guete, groessen, gewaehlt, sucht, geschaetzt, zuKlein, mindestens, passend, stufe, zielSuchen }: Werte = $props();

  /** So lange darf man tippen, bevor gesucht wird. */
  const TIPPEN = 600;
  let getippt = $state<string | null>(null);
  let uhr = 0;
  function tippen(text: string) {
    getippt = text;
    clearTimeout(uhr);
    const bytes = zielLesen(text);
    if (bytes !== null) uhr = window.setTimeout(() => zielSuchen(bytes), TIPPEN);
  }
  function fertigGetippt() {
    clearTimeout(uhr);
    const bytes = zielLesen(getippt ?? "");
    if (bytes !== null && bytes !== ziel) zielSuchen(bytes);
    getippt = null;
  }
  function vorgabe(mb: number) {
    clearTimeout(uhr);
    getippt = null;
    zielSuchen(mb * MB);
  }
  const u = $derived(urteil(guete ?? 0, zuKlein));
</script>

{#if art === "original"}
  <div class="mulde flaeche mitte">
    {#if plan?.grund}
      <b>Alles wird neu gerechnet</b><span class="leise">{plan.grund}</span>
    {:else}
      <b>{prozent(plan?.kopiert ?? 0)} werden unverändert kopiert</b><span class="leise">Beste Qualität, die Datei bleibt groß.</span>
    {/if}
  </div>
{:else if art === "stufe"}
  <div class="mulde flaeche stufen" role="group" aria-label="Qualitätsstufe">
    {#each plan?.stufen ?? [] as s (s.name)}
      <button class="stufe" aria-pressed={gewaehlt(s)} onclick={() => stufe(s)}>
        <b>{STUFENNAMEN[s.name]}</b>
        <span class="zahl">{aufloesungsname(s.aufloesung)}</span>
        <span class="zahl">{ratenname(s.bildrate)} B/s</span>
        <span class="zahl">{s.ausgabe.ton === "ohne" ? "Ohne Ton" : `${s.ausgabe.mono ? "Mono" : "Stereo"} ${s.ausgabe.ton_datenrate}`}</span>
        <span class={["zahl rechtsbuendig", { geschaetzt: !groessen[s.name]?.gerechnet }]}>{#if groessen[s.name] === undefined}<i class="fa-solid fa-spinner fa-spin leise"></i>{:else}{groesse(groessen[s.name]?.groesse ?? 0)}{/if}</span>
      </button>
    {/each}
  </div>
{:else}
  <div class="mulde flaeche mitte">
    <label class="reihe">
      <span>Höchstens</span>
      <input
        class="eingabe tafel zielfeld zahl"
        inputmode="decimal"
        aria-label="Zielgröße in Megabyte"
        value={getippt ?? (ziel === null ? "" : zielText(ziel))}
        oninput={(e) => tippen(e.currentTarget.value)}
        onblur={fertigGetippt}
      />
      <span>MB</span>
    </label>
    <Schiene wahl={(ziel ?? 0) / MB} werte={ZIELE.map((wert) => ({ wert, text: `${wert} MB` }))} waehlen={vorgabe} />
    {#if sucht}
      <div class="reihe"><i class="fa-solid fa-spinner fa-spin leise"></i><span>Prüft den Film</span></div>
    {:else}
      <div class="reihe"><i class="fa-solid fa-{u.icon} {u.farbe}"></i><span class={{ geschaetzt }}>{u.text}</span></div>
    {/if}
    <span class="leise">
      {#if zuKlein}Mit diesen Einstellungen werden es mindestens {groesse(mindestens)}.{:else if passend}Auflösung, Bildrate und Ton sind passend eingestellt.{:else}&nbsp;{/if}
    </span>
  </div>
{/if}
