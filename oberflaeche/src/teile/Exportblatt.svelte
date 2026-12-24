<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import {
    artVon,
    aufloesungsname,
    aufloesungVon,
    bildrateVon,
    erstesZiel,
    GUETE_HOECHSTENS,
    GUETE_MINDESTENS,
    gueteVon,
    istStufe,
    ratenname,
    TONRATEN,
    zielVon,
    type Art,
  } from "../lib/export";
  import { Exportvorab } from "../lib/exportvorab.svelte";
  import { groesse, kurzerPfad, prozent, zeit } from "../lib/form";
  import { befehl, fliessend, fragen } from "../lib/huelle";
  import { z } from "../lib/zustand.svelte";
  import type { Ausgabe } from "../vertrag/Ausgabe";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Exportart from "./Exportart.svelte";
  import Exportvergleich from "./Exportvergleich.svelte";
  import Kennzahl from "./Kennzahl.svelte";
  import Schiene from "./Schiene.svelte";
  import Taste from "./Taste.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
  // Ab hier gehört der Name dem Export; das Projekt heißt weiter, wie es heißt.
  // svelte-ignore state_referenced_locally
  let name = $state(projekt.name);
  let ordner = $state(z.einstellungen.exportordner ?? z.filme);
  const vorab = new Exportvorab();
  const SCHAETZWERT = "Nur geschätzt, genauer wird es mit Vorschau rechnen";

  const plan = $derived(projekt.plan);
  /** Eben Gewähltes, bis die Hülle alles davon übernommen hat; sonst verlöre ein schneller Klick den davor. */
  let eigene = $state.raw<Ausgabe | null>(null);
  let unterwegs = 0;
  const a = $derived(eigene ?? projekt.ausgabe);
  /** Beim Wechsel zur Zielgröße steht das Neue schon da, während noch gesucht wird. */
  let gesucht = $state<number | null>(null);
  const art = $derived<Art>(gesucht !== null ? "ziel" : artVon(a));
  const original = $derived(art === "original");
  const ziel = $derived(gesucht ?? zielVon(a));
  const stumm = $derived(a.ton === "ohne");

  /** Datei und Name ändern an Bild und Größe nichts. */
  const schluessel = $derived(JSON.stringify({ ...a, behaelter: null, untertitel: a.untertitel === "bild" }));
  const aktuell = $derived(vorab.geschaetzt === schluessel && !vorab.empfiehlt);
  const schaetzung = $derived(vorab.schaetzung);
  /** Nur überschlagen: Mit diesen Einstellungen ist noch nichts gerechnet. */
  const geschaetzt = $derived(!aktuell || !schaetzung?.gerechnet);
  const stufenschluessel = $derived(art === "stufe" ? JSON.stringify(plan?.stufen) : "");
  $effect(() => {
    void vorab.gerechnet;
    const stufen = stufenschluessel ? untrack(() => plan?.stufen ?? []) : [];
    if (plan && gesucht === null) return vorab.ueberschlagen(untrack(() => a), schluessel, stufen);
  });

  const guete = $derived(gueteVon(a) ?? (ziel !== null ? schaetzung?.guete : null) ?? null);
  /** Hält die Datei die Zielgröße knapp ein, steht die da; bleibt sie weit darunter, die geschätzte. */
  const amZiel = $derived(ziel !== null && (!schaetzung || !aktuell || schaetzung.groesse > ziel * 0.85) && !(aktuell && schaetzung?.zu_klein));
  const bytes = $derived(amZiel ? ziel : (schaetzung?.groesse ?? null));
  const anteil = $derived(bytes !== null && plan ? bytes / plan.originalgroesse : null);

  let letzteStufe = $state<Ausgabe | null>(null);
  let letztesZiel = $state<number | null>(null);
  /** Dieses Bild und diesen Ton hat die Suche zur Zielgröße gewählt; wer daran dreht, hat es selbst eingestellt. */
  let empfohlen = $state("");
  const kern = (x: Ausgabe) => JSON.stringify([x.hoehe, x.bildrate, x.video, x.mono, x.ton_datenrate]);

  async function setzen(neu: Partial<Ausgabe>, schicken: (name: string, werte: Record<string, unknown>) => Promise<unknown> = befehl) {
    eigene = { ...a, ...neu };
    unterwegs += 1;
    await schicken("ausgabe_setzen", { ausgabe: eigene });
    unterwegs -= 1;
    if (unterwegs === 0) eigene = null;
  }
  /** Alles am Bild geht nur, wenn neu gerechnet wird; dann steht auch der Codec fest. */
  const amBild = (neu: Partial<Ausgabe>) => ({ ...(a.video === "wie_quelle" && plan ? { video: plan.codec } : {}), ...neu });

  function artWaehlen(neu: Art) {
    if (!plan || neu === art) return;
    if (art === "stufe") letzteStufe = a;
    if (neu === "ziel") return void zielSuchen(letztesZiel ?? erstesZiel(plan.originalgroesse));
    vorab.verwerfen();
    gesucht = null;
    const stufe = plan.stufen.find((s) => s.name === "kompakt")?.ausgabe;
    void setzen(neu === "original" ? plan.original : { ...(letzteStufe ?? stufe), behaelter: a.behaelter, untertitel: a.untertitel });
  }
  async function zielSuchen(groesse: number) {
    letztesZiel = gesucht = groesse;
    const passend = await vorab.empfehlen(groesse);
    if (!passend || gesucht !== groesse) return;
    empfohlen = kern(passend);
    const { behaelter, untertitel, ton } = a;
    await setzen({ ...passend, behaelter, untertitel, ton });
    if (gesucht === groesse) gesucht = null;
  }

  const schliessen = () => (z.exportblatt = false);
  async function aendern() {
    ordner = (await fragen<string | null>("ordner_waehlen", { ab: ordner })) ?? ordner;
  }
  const bereit = $derived(plan !== null && gesucht === null);
  async function exportieren() {
    if (!bereit) return;
    schliessen();
    await befehl("exportieren", { name, ordner });
  }
  function tasten(e: KeyboardEvent) {
    if (e.key === "Escape") schliessen();
    else if (e.key === "Enter" && !(document.activeElement instanceof HTMLButtonElement)) void exportieren();
    else return;
    e.preventDefault();
  }
  onMount(() => {
    if (z.lage.laeuft) void befehl("spielen", { an: false });
  });
  onDestroy(() => void fragen("export_vorab_ende"));
</script>

<svelte:window onkeydown={tasten} />

<div class="schleier">
  <div class="blatt weit" role="dialog" aria-label="Export" aria-modal="true">
    <header class="tafelkopf">
      <h2 class="dehnen">Export</h2>
      <Taste art="ohne" icon="xmark" titel="Schließen (Esc)" klick={schliessen} />
    </header>
    <div class="zweiteilig">
      <div class="optionen">
        <Schiene
          wahl={art}
          werte={[
            { wert: "original", text: "Wie Original" },
            { wert: "stufe", text: "Qualitätsstufe" },
            { wert: "ziel", text: "Zielgröße" },
          ]}
          gesperrt={!plan}
          waehlen={artWaehlen}
        />
        <Exportart
          {art}
          {plan}
          {ziel}
          {guete}
          groessen={vorab.stufen}
          gewaehlt={(s) => istStufe(a, s)}
          sucht={gesucht !== null || !schaetzung}
          {geschaetzt}
          zuKlein={schaetzung?.zu_klein ?? false}
          mindestens={schaetzung?.groesse ?? 0}
          passend={gesucht === null && empfohlen === kern(a)}
          stufe={(s) => setzen(s.ausgabe)}
          {zielSuchen}
        />
        <div class="option">
          <span>Auflösung</span>
          <Schiene
            wahl={original || !plan ? undefined : a.hoehe}
            werte={(plan?.aufloesungen ?? []).map((x) => ({ wert: x.hoehe, text: aufloesungsname(x) }))}
            gesperrt={original}
            waehlen={(hoehe) => setzen(amBild({ hoehe: hoehe ?? null }))}
          />
        </div>
        <div class="option">
          <span>Bilder/s</span>
          <Schiene
            titel="Halbe Bildrate spart viel, Bewegungen wirken etwas weniger flüssig"
            wahl={original || !plan ? undefined : a.bildrate}
            werte={(plan?.bildraten ?? []).map((x) => ({ wert: x.wahl, text: ratenname(x) }))}
            gesperrt={original}
            waehlen={(bildrate) => setzen(amBild({ bildrate: bildrate ?? null }))}
          />
        </div>
        <div class="option">
          <span>Qualität</span>
          <div class="reihe">
            <input
              class="schieber"
              type="range"
              min={GUETE_MINDESTENS}
              max={GUETE_HOECHSTENS}
              value={guete ?? GUETE_MINDESTENS}
              style:--stand="{(((guete ?? GUETE_MINDESTENS) - GUETE_MINDESTENS) / (GUETE_HOECHSTENS - GUETE_MINDESTENS)) * 100}%"
              aria-label="Qualität"
              title={art === "ziel" ? "Folgt der Zielgröße" : "Weniger spart Platz"}
              disabled={art !== "stufe"}
              oninput={(e) => setzen(amBild({ qualitaet: { guete: e.currentTarget.valueAsNumber } }), fliessend)}
            />
            <span class="zahl prozentwert">{original || guete === null ? "" : Math.round(guete)}</span>
          </div>
        </div>
        <div class="option">
          <span>Codec</span>
          <Schiene
            titel="HEVC wird deutlich kleiner, H.264 läuft auch auf alten Geräten"
            wahl={original ? undefined : plan?.codec}
            werte={[
              { wert: "hevc", text: "HEVC" },
              { wert: "h264", text: "H.264" },
            ]}
            gesperrt={original}
            waehlen={(video) => setzen({ video })}
          />
        </div>
        <div class="rille"></div>
        <div class="option">
          <span>Ton</span>
          <Schiene
            titel="Gleich laut hebt leise Clips an und senkt laute"
            wahl={a.ton}
            werte={[
              { wert: "original", text: "Original" },
              { wert: "gleich_laut", text: "Gleich laut" },
              { wert: "ohne", text: "Ohne" },
            ]}
            waehlen={(ton) => setzen({ ton })}
          />
        </div>
        <div class="option">
          <span>Kanäle</span>
          <Schiene
            wahl={a.mono}
            werte={[
              { wert: false, text: "Stereo" },
              { wert: true, text: "Mono" },
            ]}
            gesperrt={stumm}
            waehlen={(mono) => setzen({ mono })}
          />
        </div>
        <div class="option">
          <span>Kilobit/s</span>
          <Schiene
            titel="Sprache klingt ab 48 gut, Musik ab 128"
            wahl={a.ton_datenrate}
            werte={TONRATEN.map((wert) => ({ wert, text: String(wert) }))}
            gesperrt={stumm}
            waehlen={(ton_datenrate) => setzen({ ton_datenrate })}
          />
        </div>
      </div>
      <aside class="ergebnis">
        <Exportvergleich {projekt} {schluessel} bereit={bereit && eigene === null} gerechnet={() => (vorab.gerechnet += 1)} />
        <div class="kennzahlen">
          <Kennzahl 
            name={amZiel ? "Größe höchstens" : geschaetzt ? "Größe geschätzt" : "Größe etwa"}
            wert={bytes === null ? "-" : groesse(bytes)}
            titel={geschaetzt ? SCHAETZWERT : ""}
            {geschaetzt}
          />
          <Kennzahl
            name={anteil !== null && anteil > 1.005 ? "Größer um" : "Kleiner um"}
            wert={anteil === null ? "-" : prozent(Math.abs(1 - anteil))}
            titel={plan ? `Gegenüber ${groesse(plan.originalgroesse)} wie Original` : ""}
            {geschaetzt}
          />
          <Kennzahl name="Länge" wert={zeit(projekt.dauer)} />
          <Kennzahl name="Bild" wert={plan ? `${aufloesungsname(aufloesungVon(plan, a))} · ${ratenname(bildrateVon(plan, a))}` : "-"} />
        </div>
        <div class="rille"></div>
        {#if projekt.filmzeilen.length}
          <div class="option">
            <span>Untertitel</span>
            <Schiene
              titel={original ? "Im Bild geht nicht mit Wie Original, weil dafür jedes Bild neu gerechnet wird" : "Als eigene Datei oder fest im Bild"}
              wahl={a.untertitel}
              werte={[
                { wert: "ohne", text: "Ohne" },
                { wert: "datei", text: "SRT" },
                { wert: "bild", text: "Im Bild", gesperrt: original },
              ]}
              waehlen={(untertitel) => setzen({ untertitel })}
            />
          </div>
        {/if}
        <div class="option">
          <span>Datei</span>
          <Schiene
            wahl={a.behaelter}
            werte={[
              { wert: "mp4", text: "MP4" },
              { wert: "mov", text: "MOV" },
            ]}
            waehlen={(behaelter) => setzen({ behaelter })}
          />
        </div>
        <label class="option"><span>Name</span><input class="eingabe mulde" type="text" aria-label="Name" bind:value={name} /></label>
        <div class="option">
          <span>Ordner</span>
          <div class="reihe">
            <span class="dehnen kurz leise" title={ordner}>{kurzerPfad(ordner)}</span>
            <Taste icon="folder-open" titel="Anderen Ordner wählen" klick={aendern} />
          </div>
        </div>
        {#each plan?.hinweise ?? [] as h (h)}<p class="leise hinweistext">{h}</p>{/each}
      </aside>
    </div>
    <footer>
      <Taste text="Abbrechen" titel="Schließen (Esc)" klick={schliessen} />
      <Taste icon="file-export" text="Exportieren" titel="Export starten (⏎)" gesperrt={!bereit} klick={exportieren} mehr="haupt" />
    </footer>
  </div>
</div>
