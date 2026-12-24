<script lang="ts">
  // Ein Schieber mit seinem Wert daneben. Ein Zug daran ist ein Schritt beim Widerrufen.
  interface Werte {
    name: string;
    wert: number;
    text: string;
    hoechstens: number;
    schritt?: number;
    titel: string;
    /** Wert nach einem Doppelklick */
    vorgabe: number;
    setzen: (wert: number, zug: number) => unknown;
  }
  let { name, wert, text, hoechstens, schritt = 1, titel, vorgabe, setzen }: Werte = $props();
  let zug = 0;
</script>

<div class="wert">
  <span>{name}</span>
  <div class="reihe">
    <input
      class="schieber"
      type="range"
      min="0"
      max={hoechstens}
      step={schritt}
      value={wert}
      style:--stand="{(wert / hoechstens) * 100}%"
      aria-label={titel}
      title="{titel}, Doppelklick für {vorgabe === 0 ? 'keines' : 'den Anfangswert'}"
      onpointerdown={() => (zug += 1)}
      oninput={(e) => setzen(e.currentTarget.valueAsNumber, zug)}
      ondblclick={() => setzen(vorgabe, zug)}
    />
    <span class="zahl prozentwert">{text}</span>
  </div>
</div>
