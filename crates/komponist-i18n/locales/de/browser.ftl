## Browser (`Screens.dc.html` `br()`, `ks-view.js` `browserView`; `views/browser`).

# Placeholder and accessible name of the search field (`br()`: `search:'Suchen'`).
browser-search = Suchen

# Accessible name of the segmented control.
browser-segments = Browser-Filter

# Segment 1 (`segs`).
browser-segment-all = Alle

# Segment 2.
browser-segment-instruments = Instr.

# Segment 3.
browser-segment-effects = Effekte

# Segment 4.
browser-segment-files = Dateien

# Accessible name of the row list.
browser-list = Browser-Liste

# Format and origin tag for a shipped CLAP in the browser and device pickers.
browser-bundled-device = CLAP intern


# Section of the instruments.
browser-instruments = Instrumente

# Section of the effects.
browser-effects = Effekte

# Section of the MIDI effects (WP-88): they sit in front of the instrument.
browser-midi-effects = MIDI-Effekte

# Section of hexa's factory presets.
browser-presets = Presets


# Folder and section of the recorded takes.
browser-takes = Takes

# Folder and section of the exports.
browser-exports = Exporte

# No takes yet (`browserView`).
browser-no-takes = Noch keine Aufnahmen

# No exports yet (`browserView`).
browser-no-exports = Noch keine Exporte

# Effect category label.
browser-category-eq-filter = EQ und Filter

# Effect category label.
browser-category-dynamics = Dynamik

# Effect category label.
browser-category-reverb-delay = Hall und Delay

# Effect category label.
browser-category-modulation = Modulation

browser-category-other = Weitere

# The header of the search results: the number of hits for the query.
browser-hits =
    { $count ->
        [one] 1 Treffer für „{ $query }“
       *[other] { $count } Treffer für „{ $query }“
    }

# Accessible name of a row's star.
browser-star = Favorit: { $name }
browser-file-meta = { $duration } · { $channels }
browser-project-audio = Im Projekt
browser-no-project-audio = Keine verknüpften Audio-Dateien
browser-audio-uses = { $count }×
browser-project-audio-description = { $meta } · { $path }

browser-media-files = Audio- und MIDI-Dateien
browser-audio-mono = mono
browser-audio-stereo = Stereo
browser-audio-channels = { $n } Kanäle
browser-parent-folder = Übergeordneter Ordner
browser-files-loading = Dateien werden gelesen …
browser-files-unreadable = Ordner lässt sich nicht lesen: { $why }
browser-no-media-files = Keine Audio- oder MIDI-Dateien
browser-file-unreadable = lässt sich nicht öffnen

browser-star-filter = Nur Favoriten
browser-target = Ziel
browser-no-target = Kein Ziel
browser-no-results-both = Keine Treffer im gewählten Filter und in den Favoriten
browser-no-results-star = Keine Treffer in den Favoriten
browser-no-results-segment = Keine Treffer im gewählten Filter
browser-search-all = Alle durchsuchen
browser-preset-context = { $plugin } · { $category }

browser-scanning = Plugins werden gesucht …
browser-scan-progress = Plugins werden gesucht · { $completed } / { $total }
browser-not-loaded = ▲ Nicht geladen
browser-failed-crash = Absturz
browser-failed-build = Kein Build
browser-failed-format = Format
browser-failed-other = Fehler
browser-retry-scan = Erneut prüfen
browser-drag-preset = { $name } · { $device }

browser-preview-stop = Dateivorschau stoppen
browser-preview-auto = Automatische Dateivorschau
browser-preview-failed = Datei lässt sich nicht abspielen
browser-preview-position = Position der Dateivorschau: { $time }
browser-preview-waveform = Wellenform der Dateivorschau
