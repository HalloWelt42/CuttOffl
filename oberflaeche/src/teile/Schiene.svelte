<script lang="ts" generics="T extends string | number | boolean | null">
  // Eine Wahl aus wenigen Möglichkeiten.
  interface Werte {
    /** Ohne Angabe ist nichts gewählt */
    wahl: T | undefined;
    werte: { wert: T; text: string; icon?: string; gesperrt?: boolean }[];
    waehlen: (wert: T) => unknown;
    titel?: string;
    gesperrt?: boolean;
  }
  let { wahl, werte, waehlen, titel = "", gesperrt = false }: Werte = $props();
</script>

<div class="schiene" role="group" title={titel}>
  {#each werte as { wert, text, icon, gesperrt: einzeln } (wert)}
    <button aria-pressed={!gesperrt && wert === wahl} disabled={gesperrt || einzeln} onclick={() => waehlen(wert)}
      >{#if icon}<i class="fa-solid fa-{icon}"></i>{/if}{text}</button
    >
  {/each}
</div>
