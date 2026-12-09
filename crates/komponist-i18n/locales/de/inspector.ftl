## Inspector (`Screens.dc.html` `sec`, `F`, `trackSec`, the inspector markup; `ks-view.js` `inspView`; S01, S02, S03, S10; `views/inspector`). Key prefix is the section or field group; the file is the area.

# Section "Clip".
inspector-section-clip = Clip

# Section "Spur".
inspector-section-track = Spur

# Section "Bus" of a selected bus or group (routing proposal 07-inspektor C).
inspector-section-bus = Bus

# Section "Projekt" (nothing selected).
inspector-section-project = Projekt

# Section "Auswahl" (nothing selected).
inspector-section-selection = Auswahl

# Text of the empty selection (S10).



# The clip being recorded (`meta:'nimmt auf'`).
inspector-clip-recording = nimmt auf

# Clip field "Start".
inspector-clip-start = Start

# Clip field "Länge".
inspector-clip-length = Länge

# Clip field "Loop".
inspector-clip-loop = Loop

# Clip field "Loop-Länge".
inspector-clip-loop-length = Loop-Länge

# Clip field "Transponieren".
inspector-clip-transpose = Transponieren

# Clip field "Velocity".
inspector-clip-velocity = Velocity

# Clip field "Pattern" (step clips).
inspector-clip-pattern = Pattern

# Unit of the pattern length.
inspector-clip-steps = Steps

# Clip field "Auflösung" (step clips).
inspector-clip-resolution = Auflösung

# Clip field "Swing" (step clips).
inspector-clip-swing = Swing

# Clip field "Noten" (recording).
inspector-clip-notes = Noten

# Clip field "Quantisieren" (recording).
inspector-clip-quantize = Quantisieren

# Value "an".
inspector-value-on = an

# Value "aus".
inspector-value-off = aus

# The takes list (S02 "Jeder Durchlauf wird ein eigener Take im selben Clip, wählbar im Inspector").
inspector-clip-takes = Takes

# Dropdown "Instrument".
inspector-track-instrument = Instrument

# Its entry for a track without instrument (not in the design).
inspector-track-no-instrument = Kein Instrument

# Dropdown "Eingang".
inspector-track-input = Eingang

# Its default entry.
inspector-track-all-inputs = Alle MIDI-Eingänge

# Dropdown "Kanal" (MIDI channel).
inspector-track-midi-channel = MIDI-Kanal

# Its default entry.
inspector-track-omni = Omni

# Meta action of "Kanal" (`meta:'im Mixer zeigen'`).
inspector-channel-show-in-mixer = Im Mixer zeigen

# Project field "Tempo".
inspector-project-tempo = Tempo

# Project field "Taktart".
inspector-project-meter = Taktart

# Project field "Abtastrate" (S10).
inspector-project-sample-rate = Abtastrate

# Project field "Spuren".
inspector-project-tracks = Spuren

# Unit of the project length.
inspector-project-bars = Takte

# Accessible name of the name field while renaming.
inspector-rename = Name

# Accessible name of a swatch of the track colour.
inspector-swatch = Farbe { $hue }

# Accessible name of a device row.
inspector-device = Gerät { $name }

# Notes of a take.
inspector-take-notes =
    { $n ->
        [one] 1 Note
       *[other] { $n } Noten
    }

# Name of a take without a name (a hand-drawn clip's only take has none); `$n` counts from 1.
inspector-take = Take { $n }

# Accessible name of an input row of a bus.
inspector-input-row = Eingang { $name }, { $detail }

# Selection hierarchy and subject header (K4b).
inspector-level = Inspector · { $level }
inspector-path = { $name } auswählen
inspector-colour = Spurfarbe
inspector-fold = Abschnitt { $name }
inspector-kind-midi-clip = MIDI-Clip
inspector-kind-step-clip = Step-Clip
inspector-kind-audio-clip = Audio-Clip
inspector-kind-midi-track = MIDI-Spur
inspector-kind-audio-track = Audio-Spur
inspector-objects-count = { $count } Objekte
inspector-clips-count = { $count } Clips
inspector-tracks-count = { $count } Spuren
inspector-steps-count = { $count } Steps
inspector-bar = Takt { $bar }
inspector-bar-range = Takt { $first }–{ $last }
inspector-clip-summary = { $bars } · { $detail }
inspector-track-summary = { $index } von { $total } Spuren · { $clips } { $clips ->
        [one] Clip
       *[other] Clips
    }
inspector-bus-summary = Empfängt von { $count } { $count ->
        [one] Spur
       *[other] Spuren
    }
inspector-mixed = gemischt

inspector-track-silent = spielt nicht · { $detail }

inspector-group-source = Quelle
inspector-group-receives = Empfängt von
inspector-group-signal-path = Signalweg
inspector-group-time = Zeit
inspector-group-contents = Inhalt
inspector-group-audio = Audio
inspector-group-mixer = Mixer

inspector-mixer-summary = { $level } dB · Pan { $pan } · { $count ->
    [one] 1 Gerät
   *[other] { $count } Geräte
    }

inspector-output-stereo = Kanäle 1–2

inspector-project-clips = Clips
