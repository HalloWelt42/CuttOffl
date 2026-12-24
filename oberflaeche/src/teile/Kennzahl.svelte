<script lang="ts">
  let { name, wert, titel = "" }: { name: string; wert: string; titel?: string } = $props();
</script>

<div class="tafel kennzahl" title={titel}><span class="etikett">{name}</span><b class="zahl">{wert}</b></div>
