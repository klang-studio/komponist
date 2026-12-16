## Device chain (`Screens.dc.html` `card()`, the `isDevices` markup, S05/S06 notes; `views/devices`): card texts, the add-device menu, the sidechain chip and popover, the preset menu.

# The open button of a card (`openT` default).
devices-open = Öffnen

# Toggle for the plugin editor or its generic parameter window.
devices-window = Plugin-Fenster

devices-parameter-text-failed = Der Parameterwert konnte nicht übernommen werden.

# Title of a loading card (`msg`).
devices-loading = Lädt …

# Its text (`msg2`).
devices-loading-text = Plugin wird gescannt und instanziiert.

# Title of a crashed card (`msg`).
devices-crashed = Abgestürzt

# Its text (`msg2`).
devices-crashed-text = Das Plugin wurde beendet, die Spur läuft ohne dieses Gerät weiter. Die letzte Einstellung ist gesichert.

# Title when loading failed (the status bar's "… lässt sich nicht laden"; not in S05).
devices-load-failed = Lässt sich nicht laden

# The text when loading failed (the status bar's "… lässt sich nicht laden" plus the rest of `msg2`).
devices-load-failed-text = Das Plugin lässt sich nicht laden, die Spur läuft ohne dieses Gerät weiter. Die letzte Einstellung ist gesichert.

# Title of a plugin that stopped answering ("hängt" as in the status bar; not in S05).
devices-unresponsive = Hängt

# Its text.
devices-unresponsive-text = Das Plugin antwortet nicht mehr, die Spur läuft ohne dieses Gerät weiter. Die letzte Einstellung ist gesichert.

# The button of a failed card (`btnT`) and the context menu entry.
devices-reload = Neu laden

# Title of a missing plugin (S06 label "Plugin fehlt").
devices-missing = Plugin fehlt

# Its text, from the S06 dialog.
devices-missing-text = Nicht installiert oder nicht in einem Plugin-Ordner. Die Einstellungen bleiben im Projekt gespeichert und werden wieder geladen, sobald das Plugin gefunden wird.

# A state that failed to load (WP-45 note, the status bar's text).
devices-state-warning = Zustand konnte nicht geladen werden

# Accessible name of the drop box, which also opens the add menu.
devices-add-device = Gerät hinzufügen

# The add menu's search field: hint and accessible name.
devices-add-search = Gerät suchen …

# The add menu with no match.
devices-add-no-match = Keine Treffer

# Accessible name and tooltip of the ⋯ button (handoff `aria-label="Weitere Aktionen"`).
devices-more = Weitere Aktionen

# The preset button without a matching factory preset, and the menu's name.
devices-preset = Preset

# The page switch's accessible name.
devices-pages = Seiten

# The accessible name of the operator switch on hexa's envelope page.
devices-operator = Operator

# Context menu of a parameter: set it to its default (knobs and faders: the double-click).
devices-to-default = Auf Standard

# Its shortcut column.
devices-to-default-shortcut = Doppelklick

# Its shortcut column for the controls where only the Alt-click resets (number fields, choices).
devices-to-default-alt-shortcut = Alt-Klick

# Same on macOS: ⌥ instead of Alt.
devices-to-default-alt-shortcut-mac = ⌥-Klick

# Context menu of a parameter: open the text entry.
devices-enter-value = Wert eingeben

# Accessible name of a parameter's context menu.
devices-parameter = Parameter

# Title of the FM display with free routing.
devices-fm-free = Algorithmus Frei

# Band of an EQ, in the place of a parameter (`EQ · Band 2 · Spur 1`).
devices-band = Band

# The master channel in the place of a parameter.
devices-master = Master

# Context menu: collapse the frame to its 28 px strip.
devices-collapse = Einklappen

# Context menu: expand a collapsed frame.
devices-expand = Aufklappen

# Context menu: copy the device behind itself.
devices-duplicate = Duplizieren

# Accessible name of the chain's horizontal scrollbar.
devices-scroll-h = Geräte-Kette horizontal scrollen

# Accessible name of the chain's vertical scrollbar.
devices-scroll-v = Geräte-Kette vertikal scrollen

# The header button (`+ Gerät`).
devices-add = + Gerät

# Accessible name and tooltip of the bypass switch (on = the device runs).
devices-active = Aktiv

# Tooltip detail of the switch (S05 note "Schalter (Bypass)") and context menu entry.
devices-bypass = Bypass

# Context menu: remove the device.
devices-remove = Entfernen

# Sampler pad context menu: pick a sample file.
devices-load-sample = Sample laden …

# Sampler pad context menu for a missing sample: look for the file.
devices-search = Suchen …

# Sampler pad context menu: empty the pad.
devices-remove-sample = Sample entfernen

# Under a pad whose sample file is gone.
devices-pad-missing = fehlt

# Under a pad whose sample is loading.
devices-pad-loading = Lädt …

# Under a pad whose sample could not be read.
devices-pad-failed = Fehler

# The waveform's title for a pad without a sample.
devices-no-sample = kein Sample

# Seiten und Aktionen des chromatischen Samplers.
devices-sampler-sample = Sample
devices-sampler-modulation = Modulation
devices-sampler-sample-menu = Sample
devices-sampler-fit = Ganzes Sample
devices-sampler-click-preview = Vorhören per Klick auf die Wellenform
devices-sampler-earlier = Früherer Ausschnitt
devices-sampler-later = Späterer Ausschnitt
devices-sampler-length = { $seconds } s
devices-sampler-amp-envelope = Lautstärkehüllkurve
devices-sampler-filter-envelope = Filterhüllkurve
devices-sampler-detect = Transienten erkennen
devices-sampler-add-slice = Schnitt hinzufügen
devices-sampler-remove-slice = Schnitt entfernen
devices-sampler-slice-trigger = Trigger
devices-sampler-slice = Schnitt { $number }
devices-sampler-slice-row = { $note } · { $time } ms
devices-sampler-slice-start = { $note } · Wiedergabestart
devices-sampler-midi-assignment = MIDI-Zuordnung
devices-sampler-lfo = LFO
devices-sampler-velocity = Anschlagstärke
devices-sampler-sync-preparing = Stretch wird vorbereitet …
devices-sampler-sync-unavailable = Stretch nicht verfügbar

# Accessible name of the card's context menu.
devices-device = Gerät

# Accessible name of the card row.
devices-chain = Geräte-Kette

# Readout name in the compressor graph's strip while an external sidechain source is set (shown over `devices-detector-external`; reads "Detektor: Extern").
devices-detector = Detektor

# Readout value for `devices-detector`.
devices-detector-external = Extern

# The title of volt's filter graph (followed by the type).
devices-filter = Filter

# The title of surf's wavetable graph (followed by A or B and the table).
devices-osc = Osz

# The title of volt's LFO graph (followed by the number and shape).
devices-lfo = LFO

# The sidechain chip's text (`SC`).
devices-sc = SC

# Tooltip of the sidechain chip.
devices-sc-tip = Sidechain: Das Signal einer anderen Spur steuert dieses Gerät.

# Accessible name of the chip without a source.
devices-sc-off = Sidechain: aus

# Accessible name and name of the sidechain popover's list.
devices-sc-source = Sidechain-Quelle

# The popover's first row: the device's own input.
devices-sc-internal = — (intern: Eingangssignal)

# The popover's section of the tap.
devices-sc-tap = Abgriff

# Hint under the tap while it is pre fader.
devices-sc-pre-hint = Vor Fader: Mute der Quelle ändert nichts

# Hint under the tap while it is post fader.
devices-sc-post-hint = Nach Fader: folgt Fader und Stumm, nicht Solo

# Context menu of the chip: back to the internal input.
devices-sc-remove = Quelle entfernen

# "Bass (diese Spur)": the track that holds the device.
devices-sc-this-track = diese Spur

# Placeholder of the graph: widget kind (handoff §4, WP-84).
devices-widget-knob = Regler

# Placeholder: widget kind.
devices-widget-knob-large = Großer Regler

# Placeholder: widget kind.
devices-widget-number = Zahlenfeld

# Placeholder: widget kind.
devices-widget-segment = Umschalter

# Placeholder: widget kind.
devices-widget-toggle-button = Schalt-Button

# Placeholder: widget kind.
devices-widget-dropdown = Dropdown

# Placeholder: widget kind.
devices-widget-mini-fader = Mini-Fader

# Placeholder: widget kind.
devices-widget-meter-gr = GR-Meter

# Placeholder: widget kind.
devices-widget-pad-grid = Pad-Raster

# Placeholder: widget kind.
devices-widget-fm-algorithm = FM-Algorithmus

# Placeholder: widget kind.
devices-widget-action-menu = Aktionsmenü

# Placeholder: widget kind.
devices-widget-param-list = Parameterliste

# Placeholder: widget kind.
devices-widget-param-grid = Parameterraster
devices-widget-slider-list = Schiebereglerliste
devices-canvas-animation = Beim Spielen animieren

# Placeholder: widget kind.
devices-widget-column-select = Spaltenwahl

# Placeholder: widget kind.
devices-widget-graph = Graph
devices-widget-canvas = Zeichenfläche

# The accessible name of the preset button: "Preset: Glas-Glocke" (handoff `aria-label`).
devices-preset-name = Preset: { $name }

# The accessible name of a collapsed frame (handoff `collapsed()`: "… aufklappen").
devices-expand-name = { $name } aufklappen

# The accessible name of operator column `n`: "Operator 3".
devices-operator-n = Operator { $n }

# An empty sampler pad: "Pad 3".
devices-pad = Pad { $n }

# The accessible name of a pad's context menu: "Pad Kick".
devices-pad-menu = Pad { $name }

# The waveform's title: "Pad 1 · Kick" or "Pad 1 · kein Sample" (`$sample` is the sample name or `devices-no-sample`).
devices-waveform-title = Pad { $pad } · { $sample }

# The sidechain chip's accessible name: "Sidechain: Drums".
devices-sc-chip = Sidechain: { $source }

# The reason for the tooltip when the source is the track that holds the device.
devices-sc-reason-self = Nicht möglich: „{ $name }“ ist die Spur dieses Geräts (Rückkopplung).

# … when the source is a group that contains it.
devices-sc-reason-group = Nicht möglich: „{ $name }“ enthält diese Spur (Rückkopplung).

# … when the source is fed by the device's track; `$holder` is the track that holds the device.
devices-sc-reason-fed = Nicht möglich: „{ $holder }“ gibt schon an „{ $source }“ aus (Rückkopplung).

# The accessible name of a card: "Gerät Surge XT".
devices-card = Gerät { $name }

# The text of a parameter's range: "20 Hz bis 20 kHz".
devices-range = { $min } bis { $max }
devices-marker-edit-failed = Der Schnittmarker lässt sich gerade nicht ändern.
devices-data-edit-failed = Die Gerätedaten lassen sich gerade nicht ändern.

# The closed action menu (#424): it runs an action and shows no current value.
devices-action-menu-choose = Auswählen …

# Discovered CLAP presets in a device’s context menu.

# Loading or capturing a discovered CLAP preset failed.
devices-preset-load-failed = Das Preset lässt sich nicht laden.

devices-preset-save-file = Preset speichern …

devices-preset-load-file = Preset-Datei laden …

devices-preset-files-empty = Keine Preset-Dateien

devices-preset-save-failed = Das Preset lässt sich nicht speichern.

devices-preset-saved = Preset gespeichert.

# Device card (#421): the value of a control that has no parameter under the selected option (Pixel's mode for the volume sequence).
devices-unused-value = —

# Device card, parameter list (#462): the accessible name of a filled row, `$row` its name („Route 3“), `$text` its values („Velocity → Op 2 · Level, +45 %“).
devices-param-list-row = { $row }: { $text }

# Device card, parameter list (#462): the accessible name of an empty row, `$row` its name („Route 7“).
devices-param-list-empty = { $row }: leer

# Device card, parameter list (#462): the accessible name of a control in a row, `$row` the row („Route 3“), `$column` the column („Ziel“).
devices-param-list-cell = { $row } · { $column }

# Device card, parameter list (#462): one page of rows on the switch in the list's header, rows `$first` to `$last`.
devices-param-list-rows = { $first }–{ $last }

# Device card, parameter list (#462): the accessible name of the switch between pages of rows.
devices-param-list-pages = Zeilen

# Device card, parameter grid (#460): the accessible name of a cell, `$cell` its name („Op 2 → Op 1“), `$value` its value text („4 %“).
devices-param-grid-cell = { $cell }, { $value }

# Device card, parameter grid (#460): what a switched-on Boolean cell shows.
devices-param-grid-on = an

## Part menu (parameter groups, #579): the card header of a group's page loads and saves parts.

# The word before the part the group's values come from: „aus Studio ▾“ (Kessel anatomie proposal, part menu).
devices-part-from = aus

# Tooltip and name of the part menu, `$part` the group („Snare“).
devices-part-menu = Teil laden: { $part }

# Accessible name of the part menu with the part its values come from, `$source` („Funk“, „Funk *“ once changed).
devices-part-menu-source = Teil laden: { $part }, { $source }

# The part menu when the group's values match no part and none was chosen.
devices-part-none = —

# Heading of the device's own parts in the part menu.
devices-part-factory = Mitgeliefert

# Heading of the user's saved parts in the part menu.
devices-part-saved = Eigene

# The part menu's last entry: save the group's values as a part of one's own.
devices-part-save = Teil sichern …

# Accessible name of the field that names the part being saved.
devices-part-name = Name des Teils

# Status after a part was saved.
devices-part-saved-status = Teil gesichert.

# Status when a part could not be saved.
devices-part-save-failed = Das Teil lässt sich nicht sichern.
