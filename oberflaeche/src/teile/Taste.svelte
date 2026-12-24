<script lang="ts">
  // Eine Taste. Mit `tut` gehört sie zu einer Handlung und ist gesperrt, solange die nicht geht.
  import { geht, tu, type Tatname } from "../lib/tun.svelte";

  interface Werte {
    titel: string;
    icon?: string;
    text?: string;
    tut?: Tatname;
    klick?: () => unknown;
    gesperrt?: boolean;
    art?: "taste" | "ohne";
    mehr?: string;
  }
  let { titel, icon = "", text = "", tut, klick, gesperrt = false, art = "taste", mehr = "" }: Werte = $props();
  const form = $derived(art === "ohne" ? "" : text ? (icon ? "wort" : "") : "nur");
</script>

<button
  class="{art} {form} {mehr}"
  title={titel}
  aria-label={text ? undefined : titel}
  disabled={gesperrt || (tut !== undefined && !geht(tut))}
  onclick={() => (tut ? tu(tut) : klick?.())}
  data-tut={tut}>{#if icon}<i class="fa-solid fa-{icon}"></i>{/if}{#if text}<span>{text}</span>{/if}</button
>
