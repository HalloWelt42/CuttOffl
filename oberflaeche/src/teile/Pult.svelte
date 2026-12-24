<script lang="ts">
  import { zeit } from "../lib/form";
  import { z } from "../lib/zustand.svelte";
  import type { Projektstand } from "../vertrag/Projektstand";
  import Taste from "./Taste.svelte";

  let { projekt }: { projekt: Projektstand } = $props();
  const WAS = {
    clip: "Clip entfernen, das Original bleibt (⌫)",
    ton: "Musik entfernen, die Datei bleibt (⌫)",
    untertitel: "Untertitel entfernen (⌫)",
  };
  const dauer = $derived.by(() => {
    const stand = z.lage.original ? z.video(z.lage.original)?.stand : undefined;
    return stand?.art === "bereit" ? stand.dauer : projekt.dauer;
  });
</script>

<div class="pult">
  <div class="reihe">
    <span class="zeit zahl">{zeit(z.lage.zeit)}</span>
    <span class="leise zahl zusatz von">/ {zeit(dauer)}</span>
    <Taste icon="scissors" text="Teilen" titel="Am Abspielkopf teilen (S)" tut="teilen" />
    <Taste icon="trash-can" text="Entfernen" titel={WAS[z.wahl?.art ?? "clip"]} tut="entfernen" />
  </div>
  <div class="reihe">
    <Taste icon="backward-step" titel="Zum vorigen Schnitt (↑)" tut="schnitt_zurueck" />
    <Taste icon="chevron-left" titel="Ein Bild zurück (←)" tut="bild_zurueck" />
    <Taste icon={z.lage.laeuft ? "pause" : "play"} titel="Abspielen & Pause (Leertaste)" tut="spielen" mehr="breit" />
    <Taste icon="chevron-right" titel="Ein Bild vor (→)" tut="bild_vor" />
    <Taste icon="forward-step" titel="Zum nächsten Schnitt (↓)" tut="schnitt_vor" />
  </div>
  <div class="reihe rechts">
    <Taste icon="magnifying-glass-minus" titel="Schnitt kleiner zeigen (⌘-)" tut="zoom_raus" />
    <Taste icon="magnifying-glass-plus" titel="Schnitt größer zeigen (⌘+)" tut="zoom_rein" />
    <Taste icon="arrows-left-right-to-line" titel="Alles zeigen (⇧Z)" tut="zoom_alles" />
    <Taste icon="expand" titel="Vollbild (F)" tut="vollbild" />
  </div>
</div>
