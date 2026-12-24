<script lang="ts">
  const SCHRITTE = [
    ["Öffnen", "Zieh ein Video ins Fenster. Es bleibt, wo es ist, und wird nie verändert."],
    ["Schneiden", "Stell den Abspielkopf an die Stelle und drück S. Den Rest nimmst du mit ⌫ heraus."],
    ["Kürzen", "Zieh am Rand eines Clips. Rechts oben geht es Bild für Bild."],
    ["Umstellen", "Zieh einen Clip an seinen neuen Platz."],
    ["Aussuchen", "Klick links auf ein Video, dann siehst du das ganze Original. Mit I und O markierst du eine Stelle, mit ⏎ kommt sie in den Schnitt."],
    ["Musik", "Zieh eine Musikdatei ins Fenster. Sie beginnt am Abspielkopf und lässt sich verschieben, kürzen und blenden. Der Lautsprecher links neben den Clips schaltet deren eigenen Ton aus."],
    ["Untertitel", "Liegt neben dem Video eine SRT-Datei mit demselben Namen, kommt sie von selbst mit. Du kannst auch eine ins Fenster ziehen oder die Zeilen rechts selbst schreiben."],
    ["Exportieren", "Mit \"Wie Original\" wird das meiste nur kopiert. Das geht schnell und kostet keine Qualität. Neu gerechnet werden nur die schraffierten Stellen an den Schnitten."],
    ["Verkleinern", "Nimm im Export eine Qualitätsstufe oder gib eine Zielgröße in Megabyte ein. Farbige Größen sind geschätzt. Mit \"Vorschau rechnen\" wird die Größe genauer, und im Bild vergleichst du Original und Ergebnis."],
  ] as const;
  const TASTEN = [
    ["Abspielen & Pause", "Leertaste"],
    ["Ein Bild zurück & vor", "← →"],
    ["Zehn Bilder", "⇧← ⇧→"],
    ["Fünf Sekunden", "J L"],
    ["Voriger & nächster Schnitt", "↑ ↓"],
    ["Teilen", "S"],
    ["Entfernen", "⌫"],
    ["Untertitel einfügen", "⌘T"],
    ["Anfang & Ende markieren", "I O"],
    ["Markiertes übernehmen", "⏎"],
    ["Widerrufen & Wiederholen", "⌘Z ⇧⌘Z"],
    ["Schnitt größer & kleiner", "⌘+ ⌘-"],
    ["Alles zeigen", "⇧Z"],
    ["Vollbild", "F"],
    ["Schrift größer & kleiner", "⌥⌘+ ⌥⌘-"],
    ["Export", "⌘E"],
    ["Schließen", "Esc"],
  ] as const;
</script>

<main class="start">
  <div class="oben"><h1>Hilfe</h1></div>
  <section class="gruppe">
    <span class="etikett">So geht es</span>
    <ul class="tafel schritte">
      {#each SCHRITTE as [name, text] (name)}<li><b>{name}</b><span>{text}</span></li>{/each}
    </ul>
  </section>
  <section class="gruppe">
    <span class="etikett">Tasten</span>
    <div class="tafel kuerzel">
      {#each TASTEN as [was, taste] (was)}<div><span>{was}</span><span class="zahl leise">{taste}</span></div>{/each}
    </div>
  </section>
</main>
