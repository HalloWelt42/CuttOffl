<script lang="ts">
  import { dateiname, kurzerPfad, prozent } from "../lib/form";
  import { befehl, fragen } from "../lib/huelle";
  import { melden } from "../lib/meldungen.svelte";
  import { z } from "../lib/zustand.svelte";
  import Taste from "./Taste.svelte";

  const mit = (art: string) => z.exporte.auftraege.filter((a) => a.stand.art === art);
  const laufend = $derived(mit("laeuft")[0]);
  const offen = $derived(mit("laeuft").length + mit("wartet").length + z.erkennungen.length);
  const hoert = $derived(z.erkennungen.find((e) => e.anteil !== null) ?? z.erkennungen[0]);
  const fertig = $derived(z.exporte.fertig.filter((e) => e.wann >= z.beginn));
  const anteil = $derived(laufend?.stand.art === "laeuft" ? (laufend.stand.fortschritt?.anteil ?? 0) : 0);
  const imFinder = (pfad: string) => fragen("im_finder", { pfad }).catch((g: unknown) => melden(String(g)));
</script>

<footer class="fuss">
  <b>Aktivitäten</b>
  <span class="stand zahl" title="Läuft und wartet"><i class="fa-solid fa-play"></i>{offen}</span>
  <span class="stand zahl" title="Fertig"><i class="fa-solid fa-check"></i>{fertig.length}</span>
  <span class="stand zahl" title="Fehlgeschlagen"><i class="fa-solid fa-xmark"></i>{mit("fehlgeschlagen").length}</span>
  <span class="dehnen"></span>
  {#if hoert}
    <span class="kurz">{hoert.titel}</span>
    <span class="balken"><b style:width="{(hoert.anteil ?? 0) * 100}%"></b></span>
    <span class="zahl">{prozent(hoert.anteil ?? 0)}</span>
    <Taste art="ohne" icon="xmark" titel="Erkennung abbrechen" klick={() => befehl("erkennung_abbrechen", { id: hoert.id })} />
  {/if}
  {#if laufend}
    <span class="kurz">{laufend.titel}</span>
    <span class="balken"><b style:width="{anteil * 100}%"></b></span>
    <span class="zahl">{prozent(anteil)}</span>
    <Taste art="ohne" icon="xmark" titel="Export abbrechen" klick={() => befehl("export_abbrechen", { id: laufend.id })} />
  {:else if fertig[0] && !hoert}
    {const letzter = $derived(fertig[0])}
    <span class="kurz" title={kurzerPfad(letzter.datei)}>{dateiname(letzter.datei)}</span>
    <Taste art="ohne" icon="folder-open" titel="Im Finder zeigen" klick={() => imFinder(letzter.datei)} />
  {/if}
</footer>
