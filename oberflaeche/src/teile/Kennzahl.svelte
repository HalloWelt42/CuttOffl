<script lang="ts">
  let { name, wert, titel = "", geschaetzt = false }: { name: string; wert: string; titel?: string; geschaetzt?: boolean } = $props();
</script>

<div class="tafel kennzahl" title={titel}><span class="etikett">{name}</span><b class={["zahl", { geschaetzt }]}>{wert}</b></div>
