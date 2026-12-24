<script lang="ts">
  import { prozent, zeit } from "../lib/form";
  import { befehl } from "../lib/huelle";
  import { horchbar, tu, wirdErkannt, zeileSchreiben, zeileWaehlen } from "../lib/tun.svelte";
  import { z, type Textzeile } from "../lib/zustand.svelte";
  import Taste from "./Taste.svelte";

  let suche = $state("");
  let liste = $state<HTMLElement>();

  const gesucht = $derived(suche.trim().toLowerCase());
  const zeilen = $derived(gesucht ? z.zeilen.filter((u) => u.text.toLowerCase().includes(gesucht)) : z.zeilen);
  const jetzt = $derived(new Set(z.jetzt.map((u) => u.id + u.clip)));
  const aktiv = $derived(z.jetzt[0]);
  const lauf = $derived(wirdErkannt());
  const erkennen = $derived.by(() => {
    const video = horchbar();
    if (!video) return "Dieses Video hat keinen Ton";
    const ersetzt = z.projekt?.untertitel.some((u) => u.video === video.id) ? ". Ersetzt die vorhandenen Zeilen" : "";
    return `Gesprochenes in "${video.name}" erkennen${ersetzt}`;
  });

  // Die Liste läuft mit, damit die Zeile im Bild zu sehen ist.
  $effect(() => {
    if (!liste || !aktiv || z.schreibt) return;
    liste.querySelector(`[data-zeile="${aktiv.id}"]`)?.scrollIntoView({ block: "nearest" });
  });

  function feld(e: HTMLTextAreaElement) {
    const wachsen = () => {
      e.style.height = "0";
      e.style.height = `${e.scrollHeight}px`;
    };
    wachsen();
    e.focus();
    e.select();
    e.addEventListener("input", wachsen);
    return () => e.removeEventListener("input", wachsen);
  }
  function tasten(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }, u: Textzeile) {
    e.stopPropagation();
    if (e.key === "Escape") e.currentTarget.value = u.text;
    else if (e.key !== "Enter" || e.shiftKey) return;
    e.preventDefault();
    e.currentTarget.blur();
  }
  function schreiben(u: Textzeile) {
    zeileWaehlen(u);
    z.schreibt = u.id;
  }
</script>

<div class="untertitelliste">
  <div class="reihe">
    <input class="eingabe mulde" type="text" placeholder="Suchen" aria-label="In den Untertiteln suchen" bind:value={suche} />
    <Taste icon="plus" titel="Untertitel am Abspielkopf einfügen (⌘T)" klick={() => ((suche = ""), tu("untertitel_neu"))} gesperrt={!z.zuSehen || z.schreibt !== null} />
    <Taste icon="folder-open" titel="Untertitel aus einer SRT-Datei laden" tut="untertitel_laden" />
    {#if z.erkennt}<Taste icon="microphone-lines" titel={erkennen} tut="untertitel_erkennen" />{/if}
  </div>
  <div class="mulde zeilen" bind:this={liste}>
    {#each zeilen as u (u.id + u.clip)}
      {#if z.schreibt === u.id && z.wahl?.id === u.id}
        <div class="zeile schreibt" data-zeile={u.id}>
          <span class="zahl">{zeit(u.von, false)}</span>
          <textarea
            class="mulde"
            aria-label="Text"
            title="⏎ übernimmt, ⇧⏎ neue Zeile, Esc verwirft"
            value={u.text}
            {@attach feld}
            onkeydown={(e) => tasten(e, u)}
            onblur={(e) => zeileSchreiben(u.id, e.currentTarget.value)}
          ></textarea>
        </div>
      {:else}
        <button
          class={["zeile", { jetzt: jetzt.has(u.id + u.clip), gewaehlt: z.wahl?.id === u.id }]}
          data-zeile={u.id}
          title="Klick springt hin, Doppelklick ändert den Text"
          onclick={() => zeileWaehlen(u)}
          ondblclick={() => schreiben(u)}
        >
          <span class="zahl">{zeit(u.von, false)}</span><span class="wortlaut">{u.text}</span>
        </button>
      {/if}
    {:else}
      <div class="leer">{gesucht ? "Nichts gefunden" : "Noch keine Untertitel"}</div>
    {/each}
  </div>
  <div class="reihe stand">
    {#if lauf}
      <span class="kurz">{lauf.anteil === null ? "Wartet" : "Wird erkannt"}</span>
      <span class="balken dehnen"><b style:width="{(lauf.anteil ?? 0) * 100}%"></b></span>
      <span class="zahl">{prozent(lauf.anteil ?? 0)}</span>
      <Taste art="ohne" icon="xmark" titel="Erkennung abbrechen" klick={() => befehl("erkennung_abbrechen", { id: lauf.id })} />
    {:else}
      <span class="zahl leise">{zeilen.length}</span><span class="leise">{zeilen.length === 1 ? "Zeile" : "Zeilen"}</span>
    {/if}
  </div>
</div>
