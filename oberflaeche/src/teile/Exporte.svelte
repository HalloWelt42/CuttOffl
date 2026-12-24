<script lang="ts">
  import { dateiname, datum, groesse, kurzerPfad, prozent } from "../lib/form";
  import { befehl, fragen } from "../lib/huelle";
  import { melden } from "../lib/meldungen.svelte";
  import { z } from "../lib/zustand.svelte";
  import type { Schritt } from "../vertrag/Schritt";
  import Taste from "./Taste.svelte";

  const SCHRITTE: Record<Schritt, string> = {
    vorbereiten: "Vorbereiten",
    bild: "Bild",
    ton: "Ton",
    verbinden: "Zusammenfügen",
  };
  const zeigen = (was: "im_finder" | "abspielen", pfad: string) =>
    fragen(was, { pfad }).catch((grund: unknown) => melden(String(grund)));
</script>

<main class="start">
  <div class="oben"><h1>Exporte</h1></div>
  <div class="liste">
    {#each z.exporte.auftraege as a (a.id)}
      {const s = $derived(a.stand)}
      <div class="tafel eintrag">
        {#if s.art === "fehlgeschlagen"}
          <i class="fa-solid fa-triangle-exclamation schlecht"></i>
          <div class="kurz"><b>{a.titel}</b><br /><span class="leise" title={s.meldung}>{s.meldung}</span></div>
          <span></span><span></span>
          <Taste art="ohne" icon="xmark" titel="Aus der Liste nehmen" klick={() => befehl("export_abbrechen", { id: a.id })} />
        {:else}
          {const f = $derived(s.art === "laeuft" ? s.fortschritt : null)}
          <i class="fa-solid fa-{s.art === 'laeuft' ? 'play' : 'clock'} leise"></i>
          <div class="kurz"><b>{a.titel}</b><br /><span class="leise">{f ? SCHRITTE[f.schritt] : s.art === "laeuft" ? "Beginnt" : "Wartet"}</span></div>
          <span class="balken"><b style:width="{(f?.anteil ?? 0) * 100}%"></b></span>
          <span class="zahl rechtsbuendig">{prozent(f?.anteil ?? 0)}</span>
          <Taste art="ohne" icon="xmark" titel="Export abbrechen" klick={() => befehl("export_abbrechen", { id: a.id })} />
        {/if}
      </div>
    {/each}
    {#each z.exporte.fertig as e (e.id)}
      <div class="tafel eintrag">
        <i class="fa-solid fa-check gut"></i>
        <div class="kurz"><b>{dateiname(e.datei)}</b><br /><span class="leise" title={e.datei}>{kurzerPfad(e.datei)}</span></div>
        <span class="zahl leise">{datum(e.wann)}</span>
        <span class="zahl rechtsbuendig">{groesse(e.groesse)}</span>
        <div class="reihe">
          <Taste art="ohne" icon="play" titel="Abspielen" klick={() => zeigen("abspielen", e.datei)} />
          <Taste art="ohne" icon="folder-open" titel="Im Finder zeigen" klick={() => zeigen("im_finder", e.datei)} />
          <Taste art="ohne" icon="xmark" titel="Aus der Liste nehmen, die Datei bleibt" klick={() => befehl("export_vergessen", { id: e.id })} />
        </div>
      </div>
    {/each}
    {#if !z.exporte.auftraege.length && !z.exporte.fertig.length}
      <div class="mulde leer">Hier stehen deine Exporte.</div>
    {/if}
  </div>
</main>
