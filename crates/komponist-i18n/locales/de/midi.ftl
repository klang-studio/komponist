## Import and export of Standard MIDI Files (#743).

# Project menu and title of the file dialog.
menu-import-midi = MIDI-Datei importieren …

# Project menu, context menus of a MIDI track and a MIDI clip, and title of the file dialog.
menu-export-midi = Als MIDI-Datei exportieren …

# Empty list of the file dialog.
file-no-midi = Keine MIDI-Dateien in diesem Ordner

# Name of an imported track when a track of the file holds several channels; `$name` is its name in the file, `$channel` 1 to 16.
midi-import-channel = { $name } · Kanal { $channel }

# Status after an import; the notes below may follow after " · ".
status-midi-imported =
    { $count ->
        [one] 1 MIDI-Clip importiert
       *[other] { $count } MIDI-Clips importiert
    }

# Note after an import: the project had no clips and took tempo and meter of the file.
status-midi-file-tempo = Tempo und Taktart aus der Datei

# Note after an import, after one of the others or alone: the file changes tempo or meter later on.
status-midi-changes-dropped = Spätere Tempo- und Taktwechsel fehlen

# Note after an import: the file has another tempo or meter than the project.
status-midi-project-tempo = Tempo und Taktart des Projekts bleiben

# Status: the import failed; `$file` is the path, `$why` the cause.
status-midi-import-failed = MIDI-Datei lässt sich nicht importieren · { $file } · { $why }

# Cause: the content is no MIDI file.
midi-error-invalid = keine gültige MIDI-Datei

# Cause: a type 2 file.
midi-error-sequences = Typ 2 (einzelne Patterns) wird nicht unterstützt

# Cause: positions in SMPTE frames.
midi-error-timecode = Timecode statt Takten wird nicht unterstützt

# Cause: neither notes nor controllers.
midi-error-empty = keine Noten und keine Controller

# Cause: more bytes or tracks than allowed, also for an export.
midi-error-too-large = zu groß

# Cause: events beyond the longest possible project.
midi-error-too-long = länger als ein Projekt sein kann

# Status after an export; `$file` is the file name.
status-midi-exported = { $file } exportiert

# Status: the export has no notes and no controllers.
status-midi-export-empty = Keine Noten zum Exportieren
