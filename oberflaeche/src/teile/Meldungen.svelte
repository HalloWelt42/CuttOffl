<script lang="ts">
  import { meldungen, schliessen } from "../lib/meldungen.svelte";
  import Taste from "./Taste.svelte";
</script>

<div class="meldungen" role="status">
  {#each meldungen as m (m.id)}
    <div class="meldung">
      <i class="fa-solid fa-triangle-exclamation"></i><span>{m.text}</span>
      <Taste art="ohne" icon="xmark" titel="Meldung schließen" klick={() => schliessen(m.id)} />
    </div>
  {/each}
</div>
