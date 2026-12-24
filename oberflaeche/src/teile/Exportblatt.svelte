<script lang="ts">
  import { groesse, kurzerPfad, prozent, zeit } from "../lib/form";
  import { befehl, bildadresse, fragen } from "../lib/huelle";
  import { z } from "../lib/zustand.svelte";
  import type { Ausgabe } from "../vertrag/Ausgabe";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Kennzahl from "./Kennzahl.svelte";
  import Schiene from "./Schiene.svelte";
  import Taste from "./Taste.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
  // Ab hier gehört der Name dem Export; das Projekt heißt weiter, wie es heißt.
  // svelte-ignore state_referenced_locally
  let name = $state(projekt.name);
  let ordner = $state(z.einstellungen.exportordner ?? z.filme);

  const plan = $derived(projekt.plan);
  const a = $derived(projekt.ausgabe);
  const titelclip = $derived(projekt.clips[Math.floor(projekt.clips.length / 2)]);
  /** Die Qualität zählt nur, wo neu gerechnet wird. */
  const allesNeu = $derived(!plan || plan.kopiert === 0);
  const hoehen = $derived([
    { wert: null, text: "Original" },
    ...[2160, 1080, 720].filter((h) => h < (plan?.hoehe ?? 0)).map((h) => ({ wert: h, text: `${h}p` })),
  ]);

  const setzen = (neu: Partial<Ausgabe>) => befehl("ausgabe_setzen", { ausgabe: { ...a, ...neu } });
  const schliessen = () => (z.exportblatt = false);
  async function aendern() {
    ordner = (await fragen<string | null>("ordner_waehlen", { ab: ordner })) ?? ordner;
  }
  async function exportieren() {
    schliessen();
    await befehl("exportieren", { name, ordner });
  }
  function tasten(e: KeyboardEvent) {
    if (e.key === "Escape") schliessen();
    else if (e.key === "Enter" && !(document.activeElement instanceof HTMLButtonElement)) void exportieren();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={tasten} />

<div class="schleier">
  <div class="blatt" role="dialog" aria-label="Export" aria-modal="true">
    <header class="tafelkopf">
      <h2 class="dehnen">Export</h2>
      <Taste art="ohne" icon="xmark" titel="Schließen (Esc)" klick={schliessen} />
    </header>
    <div class="zweiteilig">
      <div class="optionen">
        <label class="option"><span>Name</span><input class="eingabe mulde" type="text" bind:value={name} /></label>
        <div class="option">
          <span>Ordner</span>
          <div class="reihe">
            <span class="dehnen kurz leise" title={ordner}>{kurzerPfad(ordner)}</span>
            <Taste icon="folder-open" text="Ändern" titel="Anderen Ordner wählen" klick={aendern} />
          </div>
        </div>
        <div class="rille"></div>
        <div class="option">
          <span>Format</span>
          <Schiene
            titel="Wie Original kopiert so viel wie möglich. H.264 läuft überall, HEVC wird kleiner"
            wahl={a.video}
            werte={[
              { wert: "wie_quelle", text: "Wie Original" },
              { wert: "h264", text: "H.264" },
              { wert: "hevc", text: "HEVC" },
            ]}
            waehlen={(video) =>
              setzen({ video, untertitel: video === "wie_quelle" && a.untertitel === "bild" ? "datei" : a.untertitel })}
          />
        </div>
        <div class="option">
          <span>Auflösung</span>
          <Schiene wahl={a.hoehe} werte={hoehen} waehlen={(hoehe) => setzen({ hoehe })} />
        </div>
        <div class="option">
          <span>Qualität</span>
          <Schiene
            titel={allesNeu ? "Klein spart Platz, Hoch behält mehr Einzelheiten" : "Bleibt wie im Original"}
            gesperrt={!allesNeu}
            wahl={typeof a.qualitaet === "string" ? a.qualitaet : ""}
            werte={[
              { wert: "klein", text: "Klein" },
              { wert: "mittel", text: "Standard" },
              { wert: "hoch", text: "Hoch" },
            ]}
            waehlen={(q) => setzen({ qualitaet: q as Ausgabe["qualitaet"] })}
          />
        </div>
        <div class="rille"></div>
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
        {#if projekt.filmzeilen.length}
          <div class="option">
            <span>Untertitel</span>
            <Schiene
              titel={a.video === "wie_quelle"
                ? "Im Bild geht nur mit H.264 oder HEVC, weil dafür jedes Bild neu gerechnet wird"
                : "Als eigene Datei oder fest im Bild"}
              wahl={a.untertitel}
              werte={[
                { wert: "ohne", text: "Ohne" },
                { wert: "datei", text: "SRT-Datei" },
                { wert: "bild", text: "Im Bild", gesperrt: a.video === "wie_quelle" },
              ]}
              waehlen={(untertitel) => setzen({ untertitel })}
            />
          </div>
        {/if}
      </div>
      <aside class="ergebnis">
        <div class="bild glas titelbild">
          {#if titelclip}<img class="bild" src={bildadresse(titelclip.video, (titelclip.von + titelclip.bis) / 2, (titelclip.bis - titelclip.von) / 2)} alt="" />{/if}
        </div>
        <div class="kennzahlen">
          <Kennzahl name="Länge" wert={zeit(projekt.dauer)} />
          <Kennzahl name="Clips" wert={String(projekt.clips.length)} />
          <Kennzahl name="Kopiert" wert={prozent(plan?.kopiert ?? 0)} titel="So viel kommt unverändert aus dem Original" />
          <Kennzahl
            name="Größe etwa"
            wert={plan?.groesse ? groesse(plan.groesse) : "-"}
            titel={plan?.groesse ? "" : "Steht fest, wenn der Export fertig ist"}
          />
        </div>
        {#if plan?.grund}<p class="leise hinweistext">Alles wird neu gerechnet. {plan.grund}</p>{/if}
        {#each plan?.hinweise ?? [] as h (h)}<p class="leise hinweistext">{h}</p>{/each}
      </aside>
    </div>
    <footer>
      <Taste text="Abbrechen" titel="Schließen (Esc)" klick={schliessen} />
      <Taste icon="file-export" text="Exportieren" titel="Export starten (⏎)" gesperrt={!plan} klick={exportieren} mehr="haupt" />
    </footer>
  </div>
</div>
