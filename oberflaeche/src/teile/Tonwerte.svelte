<script lang="ts">
  import { ohneEndung, SEKUNDE, zeit } from "../lib/form";
  import { tonAendern, tonZuordnen } from "../lib/tun.svelte";
  import type { Tonstand } from "../vertrag/Tonstand";
  import Kennzahl from "./Kennzahl.svelte";
  import Regler from "./Regler.svelte";
  import Taste from "./Taste.svelte";

  let { stueck }: { stueck: Tonstand } = $props();
  const LAENGSTE_BLENDE = 10;
  const laenge = $derived(stueck.bis - stueck.von);
  const sekunden = (mikro: number) => mikro / SEKUNDE;
  const alsText = (mikro: number) => `${sekunden(mikro).toFixed(1).replace(".", ",")} s`;
</script>

<div class="rollen werte">
  <div class="wer"><b class="kurz" title={stueck.pfad}>{ohneEndung(stueck.name)}</b></div>
  {#if stueck.stand.art === "fehlt"}
    <div class="hinweis">
      <span>Die Datei liegt nicht mehr am alten Ort.</span>
      <Taste icon="folder-open" text="Datei zeigen" titel={stueck.pfad} klick={() => tonZuordnen(stueck.id)} />
    </div>
  {:else if stueck.stand.art === "fehler"}
    <div class="hinweis"><span>{stueck.stand.meldung}</span></div>
  {/if}
  <Regler
    name="Ton"
    titel="Lautstärke"
    wert={stueck.lautstaerke}
    text="{stueck.lautstaerke} %"
    hoechstens={200}
    vorgabe={100}
    setzen={(lautstaerke, zug) => tonAendern(stueck.id, { lautstaerke }, `tonlaut ${stueck.id} ${zug}`)}
  />
  <Regler
    name="Einblenden"
    titel="Einblenden"
    wert={sekunden(stueck.einblenden)}
    text={alsText(stueck.einblenden)}
    hoechstens={LAENGSTE_BLENDE}
    schritt={0.1}
    vorgabe={0}
    setzen={(s, zug) => tonAendern(stueck.id, { einblenden: Math.round(s * SEKUNDE) }, `ein ${stueck.id} ${zug}`)}
  />
  <Regler
    name="Ausblenden"
    titel="Ausblenden"
    wert={sekunden(stueck.ausblenden)}
    text={alsText(stueck.ausblenden)}
    hoechstens={LAENGSTE_BLENDE}
    schritt={0.1}
    vorgabe={0}
    setzen={(s, zug) => tonAendern(stueck.id, { ausblenden: Math.round(s * SEKUNDE) }, `aus ${stueck.id} ${zug}`)}
  />
  <div class="kennzahlen">
    <Kennzahl name="Beginnt" wert={zeit(stueck.ab)} />
    <Kennzahl name="Länge" wert={zeit(laenge)} />
  </div>
</div>
