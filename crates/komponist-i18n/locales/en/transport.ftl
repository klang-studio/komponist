## H2 project and transport header.

# Play button: name and tooltip.
transport-play = Play

# Stop button: name and tooltip.
transport-stop = Stop

# Record button: name and tooltip.
transport-record = Record

# Loop toggle.
transport-loop = Loop

# Metronome toggle.
transport-metronome = Metronome

# Count-in toggle (one bar).
transport-count-in = Count-in 1

# Name of the position readout (10.2.120).
transport-position = Position

# Name of the time readout (00:17.902).
transport-time = Time

# Name of the tempo field.
transport-tempo = Tempo

# Name of the meter readout ("4/4", as in the inspector, S06).
transport-meter = Time signature

# Name of the CPU readout.
transport-cpu = CPU

# CPU load as shown, `$pct` is the rounded number.
transport-cpu-value = { $pct }%

# Name of the master meter.
transport-master = Master level

# Name of the project menu button.
transport-menu = Project Menu

# Chip without an audio device (S07) and the status bar's text for it.
transport-no-device = No audio device

# AccessKit text of the project name while the project has unsaved changes.
transport-project-unsaved = { $name }, unsaved

## The project menu.

# Menu item: new project.
transport-menu-new = New Project

# Menu item: open a project (needs more input).
transport-menu-open = Open Project…

# Menu item: save.
transport-menu-save = Save

# Menu item: save under another name (needs more input).
transport-menu-save-as = Save As…

# Menu item: copy the samples next to the project, then save.
transport-menu-collect = Collect and Save

# Menu item: export a WAV file (needs more input).
transport-menu-export = Export WAV…

# Menu item: back to the start screen.
transport-menu-start = Go to Start Screen

## Tooltips of the icon toggles (the names above stay the AccessKit names).

# Tooltip of the count-in toggle while it is on, `$bars` is the number of bars.
transport-count-in-tip = Count-in: { $bars } { $bars ->
        [one] bar
       *[other] bars
    }

# Tooltip of the count-in toggle while it is off.
transport-count-in-off-tip = Count-in: off

## The master display left of the CPU readout (#34, master-scope proposal, variant A): its accessible name says
## the picture and the tooltip (also its accessible description) describes what it shows.

# Name of the master display while it shows the waveform.
transport-scope-oscilloscope = Master display: oscilloscope

# Name of the master display while it shows the spectrum.
transport-scope-spectrum = Master display: spectrum

# Tooltip and description of the master display while it shows the waveform.
transport-scope-oscilloscope-tip = Shows the master output as a waveform.

# Tooltip and description of the master display while it shows the spectrum.
transport-scope-spectrum-tip = Shows the frequency spectrum of the master output.

transport-start = Go to Start
transport-undo = Undo
transport-redo = Redo
transport-view = View
transport-meter-caption = Meter
transport-tempo-caption = BPM
transport-cpu-detail = CPU · { $load }
