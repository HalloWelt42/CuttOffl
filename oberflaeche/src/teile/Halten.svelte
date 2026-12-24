<script lang="ts">
  // Eine Taste, die erst wirkt, wenn sie eine Sekunde gehalten wird. Für alles, was etwas wegnimmt.
  let { titel, icon, text, fertig }: { titel: string; icon: string; text: string; fertig: () => unknown } = $props();
  let haelt = $state(false);
  let uhr: ReturnType<typeof setTimeout> | undefined;

  function beginnen() {
    if (haelt) return;
    haelt = true;
    uhr = setTimeout(() => {
      haelt = false;
      void fertig();
    }, 1000);
  }
  function loslassen() {
    clearTimeout(uhr);
    haelt = false;
  }
  const loest = (e: KeyboardEvent) => e.key === " " || e.key === "Enter";
</script>

<button
  class={["taste halten", { haelt }]}
  title={titel}
  onpointerdown={beginnen}
  onpointerup={loslassen}
  onpointerleave={loslassen}
  onblur={loslassen}
  onkeydown={(e) => loest(e) && (e.preventDefault(), beginnen())}
  onkeyup={loslassen}><i class="fa-solid fa-{icon}"></i><span>{text}</span></button
>
