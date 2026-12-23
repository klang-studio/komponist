## Import and export of Standard MIDI Files (#743).

# Project menu and title of the file dialog.
menu-import-midi = Import MIDI File…

# Project menu, context menus of a MIDI track and a MIDI clip, and title of the file dialog.
menu-export-midi = Export as MIDI File…

# Empty list of the file dialog.
file-no-midi = No MIDI files in this folder

# Name of an imported track when a track of the file holds several channels; `$name` is its name in the file, `$channel` 1 to 16.
midi-import-channel = { $name } · Channel { $channel }

# Status after an import; the notes below may follow after " · ".
status-midi-imported =
    { $count ->
        [one] 1 MIDI clip imported
       *[other] { $count } MIDI clips imported
    }

# Note after an import: the project had no clips and took tempo and meter of the file.
status-midi-file-tempo = Tempo and time signature from the file

# Note after an import, after one of the others or alone: the file changes tempo or meter later on.
status-midi-changes-dropped = Later tempo and time signature changes are missing

# Note after an import: the file has another tempo or meter than the project.
status-midi-project-tempo = Project tempo and time signature unchanged

# Status: the import failed; `$file` is the path, `$why` the cause.
status-midi-import-failed = Could not import MIDI file · { $file } · { $why }

# Cause: the content is no MIDI file.
midi-error-invalid = not a valid MIDI file

# Cause: a type 2 file.
midi-error-sequences = type 2 (separate patterns) is not supported

# Cause: positions in SMPTE frames.
midi-error-timecode = timecode instead of bars is not supported

# Cause: neither notes nor controllers.
midi-error-empty = no notes and no controllers

# Cause: more bytes or tracks than allowed, also for an export.
midi-error-too-large = too large

# Cause: events beyond the longest possible project.
midi-error-too-long = longer than a project can be

# Status after an export; `$file` is the file name.
status-midi-exported = { $file } exported

# Status: the export has no notes and no controllers.
status-midi-export-empty = No notes to export
