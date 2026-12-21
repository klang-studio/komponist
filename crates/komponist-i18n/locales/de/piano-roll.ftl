## Piano roll (`Screens.dc.html` S01 editor, `Prototyp.dc.html` `pr`; `views/piano_roll`). Grid, snap and zoom buttons are in `view-common.ftl`.

# Accessible name of the tool switch.
piano-roll-tools = Werkzeug

# Tool 1.
piano-roll-pointer = Zeiger

# Tool 2.
piano-roll-pencil = Stift

# Tool 3.
piano-roll-eraser = Radierer

# The quantise button.
piano-roll-quantize = Quantisieren
piano-roll-legato = Legato
piano-roll-legato-hint = Ausgewählte Noten leicht überlappen lassen

# Label of the velocity lane.
piano-roll-velocity-label = Vel

# Accessible name of the velocity field.
piano-roll-velocity = Velocity

# The length field (key and accessible name).
piano-roll-length = Länge

# The key field (key and accessible name).
piano-roll-note = Note

# Accessible name of the note grid (group of the notes).
piano-roll-notes = Noten

# Accessible name of the keyboard.
piano-roll-keyboard = Klaviatur

# Accessible name of the velocity lane.
piano-roll-velocity-lane = Velocity-Spur

# Accessible name of a key of the keyboard; `$note` is the note name ("C4").
piano-roll-key = Taste { $note }

# Status text while the velocity is dragged.
piano-roll-velocity-status = Velocity { $velocity }

# Instrument names in the keyboard and on MIDI notes.
piano-roll-named-key = Taste { $note }, { $name }
piano-roll-named-pitch = { $name } · { $note }
piano-roll-silent = stumm
piano-roll-key-switch = Umschalttaste ohne eigenen Klang

piano-roll-lane-menu = Spurauswahl
piano-roll-cc = CC { $number }
piano-roll-pitch-bend = Tonhöhe
piano-roll-channel-pressure = Kanaldruck
piano-roll-channel-pressure-label = Druck
piano-roll-controller-pencil = Freihand
piano-roll-controller-line = Linie
piano-roll-controller-select = Auswählen und verschieben
piano-roll-move-with-notes = Mit Noten verschieben
piano-roll-controller-point = { $lane } · { $position } · Wert { $value }
undo-controller-points = Controller-Punkte bearbeiten
piano-roll-all-cc = Alle CC
