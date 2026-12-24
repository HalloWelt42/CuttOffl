<script lang="ts">
  import { groesse, kurzerPfad } from "../lib/form";
  import { befehl, fragen } from "../lib/huelle";
  import { einstellen } from "../lib/tun.svelte";
  import { z } from "../lib/zustand.svelte";
  import Erkennungskarte from "./Erkennungskarte.svelte";
  import Halten from "./Halten.svelte";
  import Schiene from "./Schiene.svelte";
  import Taste from "./Taste.svelte";

  const e = $derived(z.einstellungen);
  let belegt = $state<number | null>(null);
  const messen = async () => (belegt = await fragen<number>("speicher_groesse"));
  $effect(() => void messen());

  async function ordner() {
    const neu = await fragen<string | null>("ordner_waehlen", { ab: e.exportordner ?? z.filme });
    if (neu) await einstellen({ exportordner: neu });
  }
  async function leeren() {
    await befehl("speicher_leeren");
    await messen();
  }
</script>

<main class="start">
  <div class="oben"><h1>Einstellungen</h1></div>
  <section class="gruppe">
    <span class="etikett">Darstellung</span>
    <div class="tafel">
      <div class="einstellung">
        <span>Farben</span><span></span>
        <Schiene
          wahl={e.thema}
          werte={[
            { wert: "dunkel", text: "Dunkel", icon: "moon" },
            { wert: "hell", text: "Hell", icon: "sun" },
            { wert: "system", text: "System", icon: "display" },
          ]}
          waehlen={(thema) => einstellen({ thema })}
        />
      </div>
      <div class="einstellung">
        <span>Schrift</span><span></span>
        <Schiene
          wahl={e.schrift}
          werte={[
            { wert: 0, text: "Normal" },
            { wert: 1, text: "Groß" },
            { wert: 2, text: "Sehr groß" },
          ]}
          waehlen={(schrift) => einstellen({ schrift })}
        />
      </div>
    </div>
  </section>
  <section class="gruppe">
    <span class="etikett">Export</span>
    <div class="tafel">
      <div class="einstellung">
        <span>Ordner</span><span class="kurz leise" title={e.exportordner ?? z.filme}>{kurzerPfad(e.exportordner ?? z.filme)}</span>
        <div class="reihe">
          <Taste
            icon="rotate-left"
            titel="Wieder {kurzerPfad(z.filme)}"
            gesperrt={e.exportordner === null}
            klick={() => einstellen({ exportordner: null })}
          />
          <Taste icon="folder-open" text="Ändern" titel="Anderen Ordner wählen" klick={ordner} />
        </div>
      </div>
    </div>
  </section>
  {#if z.erkennt}<Erkennungskarte />{/if}
  <section class="gruppe">
    <span class="etikett">Frühere Projekte</span>
    <div class="tafel">
      <div class="einstellung">
        <span>Übernehmen</span><span class="leise">Aus dem Datenordner der CuttOffl-Fassung für den Browser. Er bleibt, wie er ist.</span>
        <Taste icon="folder-open" text="Ordner wählen" titel="Ordner mit den früheren Projekten wählen" tut="altprojekte" />
      </div>
    </div>
  </section>
  <section class="gruppe">
    <span class="etikett">Zwischenspeicher</span>
    <div class="tafel">
      <div class="einstellung">
        <span class="zahl">{belegt === null ? "" : groesse(belegt)}</span>
        <span class="leise">Vorschaubilder und Vorschaukopien. Was fehlt, entsteht beim Öffnen neu.</span>
        <Halten icon="broom" text="Halten zum Leeren" titel="Eine Sekunde halten. Videos, Projekte und Exporte bleiben" fertig={leeren} />
      </div>
    </div>
  </section>
</main>
