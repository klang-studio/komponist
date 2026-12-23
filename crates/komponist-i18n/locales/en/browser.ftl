## Browser (`Screens.dc.html` `br()`, `ks-view.js` `browserView`; `views/browser`).

# Placeholder and accessible name of the search field (`br()`: `search:'Suchen'`).
browser-search = Search

# Accessible name of the segmented control.
browser-segments = Browser filter

# Segment 1 (`segs`).
browser-segment-all = All

# Segment 2.
browser-segment-instruments = Instr.

# Segment 3.
browser-segment-effects = Effects

# Segment 4.
browser-segment-files = Files

# Accessible name of the row list.
browser-list = Browser list

# Format and origin tag for a shipped CLAP in the browser and device pickers.
browser-bundled-device = Bundled CLAP


# Section of the instruments.
browser-instruments = Instruments

# Section of the effects.
browser-effects = Effects

# Section of the MIDI effects (WP-88): they sit in front of the instrument.
browser-midi-effects = MIDI Effects

# Section of hexa's factory presets.
browser-presets = Presets


# Folder and section of the recorded takes.
browser-takes = Takes

# Folder and section of the exports.
browser-exports = Exports

# No takes yet (`browserView`).
browser-no-takes = No recordings yet

# No exports yet (`browserView`).
browser-no-exports = No exports yet

# Effect category label.
browser-category-eq-filter = EQ and Filter

# Effect category label.
browser-category-dynamics = Dynamics

# Effect category label.
browser-category-reverb-delay = Reverb and Delay

# Effect category label.
browser-category-modulation = Modulation

browser-category-other = Other

# The header of the search results: the number of hits for the query.
browser-hits =
    { $count ->
        [one] 1 result for “{ $query }”
       *[other] { $count } results for “{ $query }”
    }

# Accessible name of a row's star.
browser-star = Favorite: { $name }
browser-file-meta = { $duration } · { $channels }
browser-project-audio = In Project
browser-no-project-audio = No linked audio files
browser-audio-uses = { $count }×
browser-project-audio-description = { $meta } · { $path }

browser-media-files = Audio and MIDI Files
browser-audio-mono = mono
browser-audio-stereo = stereo
browser-audio-channels = { $n } channels
browser-parent-folder = Parent Folder
browser-files-loading = Reading files…
browser-files-unreadable = Cannot read folder: { $why }
browser-no-media-files = No audio or MIDI files
browser-file-unreadable = cannot be opened

browser-star-filter = Favorites only
browser-target = Target
browser-no-target = No target
browser-no-results-both = No results in the current filter and favorites
browser-no-results-star = No results in favorites
browser-no-results-segment = No results in the current filter
browser-search-all = Search all
browser-preset-context = { $plugin } · { $category }

browser-scanning = Scanning plugins …
browser-scan-progress = Scanning plugins · { $completed } / { $total }
browser-not-loaded = ▲ Not loaded
browser-failed-crash = Crash
browser-failed-build = No build
browser-failed-format = Format
browser-failed-other = Error
browser-retry-scan = Retry scan
browser-drag-preset = { $name } · { $device }

browser-preview-stop = Stop File Preview
browser-preview-auto = Auto-Preview Files
browser-preview-failed = Cannot play file
browser-preview-position = File preview position: { $time }
browser-preview-waveform = File preview waveform
