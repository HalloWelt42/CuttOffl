<script lang="ts">
  // Die Anbindung für Spracherkennung: ob sie antwortet, wo sie liegt und welches Modell zuhört.
  import { befehl, fragen } from "../lib/huelle";
  import type { Erkennungsdienst } from "../vertrag/Erkennungsdienst";
  import Taste from "./Taste.svelte";

  let dienst = $state.raw<Erkennungsdienst | null>(null);
  let prueft = $state(false);
  async function pruefen() {
    prueft = true;
    dienst = await fragen<Erkennungsdienst | null>("erkennungsdienst");
    prueft = false;
  }
  $effect(() => void pruefen());
  async function waehlen(modell: string) {
    if (dienst) dienst = { ...dienst, modell };
    await befehl("erkennungsmodell", { modell });
  }
  const bereit = $derived(dienst !== null && dienst.grund === null);
</script>

<section class="gruppe">
  <span class="etikett">Spracherkennung</span>
  <div class="tafel">
    <div class="einstellung">
      <span class="reihe"><span class={["lampe", { an: bereit, aus: dienst?.grund }]}></span>{dienst === null ? "Wird geprüft" : bereit ? "Verbunden" : "Nicht erreichbar"}</span>
      <span class="leise">{dienst?.grund ?? dienst?.adresse ?? ""}</span>
      <Taste icon="rotate" titel="Noch einmal prüfen" gesperrt={prueft} klick={pruefen} />
    </div>
    <div class="einstellung">
      <span>Modell</span><span class="leise">Nur der Ton des Videos geht dorthin.</span>
      {#if bereit}
        <select
          class="taste auswahlfeld"
          aria-label="Modell"
          value={dienst?.modell}
          onchange={(e) => waehlen(e.currentTarget.value)}
        >
          {#each dienst?.modelle ?? [] as m (m.kennung)}<option value={m.kennung}>{m.name}</option>{/each}
        </select>
      {/if}
    </div>
  </div>
</section>
