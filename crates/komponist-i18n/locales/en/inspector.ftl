## Inspector (`Screens.dc.html` `sec`, `F`, `trackSec`, the inspector markup; `ks-view.js` `inspView`; S01, S02, S03, S10; `views/inspector`). Key prefix is the section or field group; the file is the area.

# Section "Clip".
inspector-section-clip = Clip

# Section "Spur".
inspector-section-track = Track

# Section "Bus" of a selected bus or group (routing proposal 07-inspektor C).
inspector-section-bus = Bus

# Section "Projekt" (nothing selected).
inspector-section-project = Project

# Section "Auswahl" (nothing selected).
inspector-section-selection = Selection

# Text of the empty selection (S10).



# The clip being recorded (`meta:'nimmt auf'`).
inspector-clip-recording = recording

# Clip field "Start".
inspector-clip-start = Start

# Clip field "Länge".
inspector-clip-length = Length

# Clip field "Loop".
inspector-clip-loop = Loop

# Clip field "Loop-Länge".
inspector-clip-loop-length = Loop length

# Clip field "Transponieren".
inspector-clip-transpose = Transpose

# Clip field "Velocity".
inspector-clip-velocity = Velocity

# Clip field "Pattern" (step clips).
inspector-clip-pattern = Pattern

# Unit of the pattern length.
inspector-clip-steps = Steps

# Clip field "Auflösung" (step clips).
inspector-clip-resolution = Resolution

# Clip field "Swing" (step clips).
inspector-clip-swing = Swing

# Clip field "Noten" (recording).
inspector-clip-notes = Notes

# Clip field "Quantisieren" (recording).
inspector-clip-quantize = Quantize

# Value "an".
inspector-value-on = on

# Value "aus".
inspector-value-off = off

# The takes list (S02 "Jeder Durchlauf wird ein eigener Take im selben Clip, wählbar im Inspector").
inspector-clip-takes = Takes

# Dropdown "Instrument".
inspector-track-instrument = Instrument

# Its entry for a track without instrument (not in the design).
inspector-track-no-instrument = No Instrument

# Dropdown "Eingang".
inspector-track-input = Input

# Its default entry.
inspector-track-all-inputs = All MIDI inputs

# Dropdown "Kanal" (MIDI channel).
inspector-track-midi-channel = MIDI Channel

# Its default entry.
inspector-track-omni = Omni

# Meta action of "Kanal" (`meta:'im Mixer zeigen'`).
inspector-channel-show-in-mixer = Show in Mixer

# Project field "Tempo".
inspector-project-tempo = Tempo

# Project field "Taktart".
inspector-project-meter = Time signature

# Project field "Abtastrate" (S10).
inspector-project-sample-rate = Sample rate

# Project field "Spuren".
inspector-project-tracks = Tracks

# Unit of the project length.
inspector-project-bars = Bars

# Accessible name of the name field while renaming.
inspector-rename = Name

# Accessible name of a swatch of the track colour.
inspector-swatch = Color { $hue }

# Accessible name of a device row.
inspector-device = Device { $name }

# Notes of a take.
inspector-take-notes =
    { $n ->
        [one] 1 note
       *[other] { $n } notes
    }

# Name of a take without a name (a hand-drawn clip's only take has none); `$n` counts from 1.
inspector-take = Take { $n }

# Accessible name of an input row of a bus.
inspector-input-row = Input { $name }, { $detail }

# Selection hierarchy and subject header (K4b).
inspector-level = Inspector · { $level }
inspector-path = Select { $name }
inspector-colour = Track color
inspector-fold = Section { $name }
inspector-kind-midi-clip = MIDI clip
inspector-kind-step-clip = Step clip
inspector-kind-audio-clip = Audio clip
inspector-kind-midi-track = MIDI track
inspector-kind-audio-track = Audio track
inspector-objects-count = { $count } objects
inspector-clips-count = { $count } clips
inspector-tracks-count = { $count } tracks
inspector-steps-count = { $count } steps
inspector-bar = Bar { $bar }
inspector-bar-range = Bars { $first }–{ $last }
inspector-clip-summary = { $bars } · { $detail }
inspector-track-summary = { $index } of { $total } tracks · { $clips } { $clips ->
        [one] clip
       *[other] clips
    }
inspector-bus-summary = Receives from { $count } { $count ->
        [one] track
       *[other] tracks
    }
inspector-mixed = mixed

inspector-track-silent = Silent · { $detail }

inspector-group-source = Source
inspector-group-receives = Receives from
inspector-group-signal-path = Signal Path
inspector-group-time = Time
inspector-group-contents = Contents
inspector-group-audio = Audio
inspector-group-mixer = Mixer

inspector-mixer-summary = { $level } dB · Pan { $pan } · { $count ->
    [one] 1 device
   *[other] { $count } devices
    }

inspector-output-stereo = Channels 1–2

inspector-project-clips = Clips
