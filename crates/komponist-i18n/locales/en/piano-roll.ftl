## Piano roll (`Screens.dc.html` S01 editor, `Prototyp.dc.html` `pr`; `views/piano_roll`). Grid, snap and zoom buttons are in `view-common.ftl`.

# Accessible name of the tool switch.
piano-roll-tools = Tool

# Tool 1.
piano-roll-pointer = Pointer

# Tool 2.
piano-roll-pencil = Pencil

# Tool 3.
piano-roll-eraser = Eraser

# The quantise button.
piano-roll-quantize = Quantize
piano-roll-legato = Legato
piano-roll-legato-hint = Extend selected notes so they overlap slightly

# Label of the velocity lane.
piano-roll-velocity-label = Vel

# Accessible name of the velocity field.
piano-roll-velocity = Velocity

# The length field (key and accessible name).
piano-roll-length = Length

# The key field (key and accessible name).
piano-roll-note = Note

# Accessible name of the note grid (group of the notes).
piano-roll-notes = Notes

# Accessible name of the keyboard.
piano-roll-keyboard = Keyboard

# Accessible name of the velocity lane.
piano-roll-velocity-lane = Velocity lane

# Accessible name of a key of the keyboard; `$note` is the note name ("C4").
piano-roll-key = Key { $note }

# Status text while the velocity is dragged.
piano-roll-velocity-status = Velocity { $velocity }

# Instrument names in the keyboard and on MIDI notes.
piano-roll-named-key = Key { $note }, { $name }
piano-roll-named-pitch = { $name } · { $note }
piano-roll-silent = silent
piano-roll-key-switch = Key switch, produces no sound

piano-roll-lane-menu = Choose lane
piano-roll-cc = CC { $number }
piano-roll-pitch-bend = Pitch bend
piano-roll-channel-pressure = Channel pressure
piano-roll-channel-pressure-label = Pressure
piano-roll-controller-pencil = Freehand
piano-roll-controller-line = Line
piano-roll-controller-select = Select and move
piano-roll-move-with-notes = Move with notes
piano-roll-controller-point = { $lane } · { $position } · Value { $value }
undo-controller-points = Edit controller points
piano-roll-all-cc = All CCs
