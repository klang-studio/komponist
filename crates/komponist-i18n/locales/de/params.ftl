## Value texts (`komponist_model::params::ValueTexts`): switch states and the percent suffix.

# A switch that is on.
value-on = Ein

# A switch that is off, and the lowest value of a time that means off.
value-off = Aus

# Suffix of a percent value (German with a space, English without).
value-percent = { " " }%

# hexa algorithm 0: free routing.
value-free = Frei

# Sampler end point at its maximum: plays to the end of the sample.
value-end = Ende

# volt glide and fade at their lowest value (lower case in the German UI).
value-off-lower = aus

# pixel: a loop or release step that is not set (lower case like value-off-lower).
value-none = keine

# volt octave offsets: the unit after the number.
value-unit-octave = Okt.

## Parameter names shared by several devices.

# Attack time.
param-attack = Attack

# Decay time.
param-decay = Decay

# Sustain level.
param-sustain = Sustain

# Release time.
param-release = Release

# Feedback.
param-feedback = Feedback

# Dry/wet mix.
param-mix = Mix

# Saturation.
param-drive = Drive

# Portamento time.
param-glide = Glide

# Stereo spread.
param-spread = Spread

# Tuning in semitones.
param-tune = Tune

# Unison detune.
param-detune = Detune

# Unison voices.
param-unison = Unison

# Master volume.
param-volume = Lautstärke

# Stereo width.
param-width = Breite

# Filter cutoff.
param-cutoff = Cutoff

# Filter resonance.
param-resonance = Resonanz

# Frequency ratio (hexa) or compressor ratio.
param-ratio = Ratio

# Lookahead switch.
param-lookahead = Lookahead

# Rate of an LFO or the arpeggiator.
param-rate = Rate

# Gate length of the arpeggiator.
param-gate = Gate

# A mode choice.
param-mode = Modus

# A type choice.
param-type = Typ

# volt key tracking and per-key LFO restart.
param-key = Key

# Tempo sync switch.
param-sync = Sync

# Fade-in time.
param-fade = Fade

# Velocity sensitivity.
param-velocity = Velocity

# Pan of a Sampler pad.
param-pan = Pan

# volt sub oscillator level.
param-sub = Sub

# volt analog drift.
param-analog = Analog

# volt pitch-bend range.
param-bend = Bend

# Compressor threshold.
param-threshold = Threshold

# Compressor makeup gain.
param-makeup = Makeup

# Compressor stereo link.
param-link = Link

# Limiter ceiling.
param-ceiling = Ceiling

# Reverb diffusion.
param-diffusion = Diffusion

# Delay time.
param-time = Zeit

# Reverb pre-delay.
param-pre-delay = Pre-Delay

# Delay low cut.
param-low-cut = Low Cut

# Delay high cut.
param-high-cut = High Cut

# volt LFO unipolar switch.
param-lfo-uni = Uni

## hexa: one parameter per patch field (`device.rs`).

# hexa: fixed algorithm 1–32 (derived from the routing), 0 = free routing.
param-hexa-algorithm = Algorithmus

# hexa: master balance.
param-hexa-balance = Balance

# hexa: the level of an operator; the number is appended („Op 1“).
param-hexa-op-level = Op

# hexa: whether the operator is heard (a carrier); the number is appended.
param-hexa-op-output = Träger

# hexa: which value sets an operator's pitch (ratio, semitones, Hz); the number is appended.
param-hexa-pitch-mode = Pitch-Modus

# hexa: an operator's transposition in semitones; the number is appended.
param-hexa-semitones = Halbton

# hexa: an operator's fixed frequency; the number is appended.
param-hexa-frequency = Freq

# hexa: an operator's waveform; the number is appended.
param-hexa-wave = Welle

# hexa: how an operator modulates others; the number is appended.
param-hexa-fm-mode = FM-Modus

# hexa: the resonance of a filter operator, short for its one-column knob; the number is appended.
param-hexa-resonance = Resonanz

# hexa: an operator's wavefolder; the number is appended.
param-hexa-fold = Fold

# hexa: key scaling break point; the number is appended.
param-hexa-key-break = Break

# hexa: level scaling below the break point; the number is appended.
param-hexa-key-left = Key L

# hexa: level scaling above the break point; the number is appended.
param-hexa-key-right = Key R

# hexa: envelope speed by key; the number is appended.
param-hexa-key-rate = Key Rate

# hexa: how much operator `$op` modulates operator `$target`.
param-hexa-op-to = Op { $op } → Op { $target }

# hexa: envelope or LFO delay.
param-hexa-delay = Delay

# hexa: envelope hold.
param-hexa-hold = Hold

# hexa: envelope loop.
param-hexa-loop = Loop

# hexa: envelope attack curve.
param-hexa-attack-curve = Kurve A

# hexa: envelope decay curve.
param-hexa-decay-curve = Kurve D

# hexa: envelope release curve.
param-hexa-release-curve = Kurve R

# hexa: LFO waveform.
param-hexa-shape = Form

# hexa: LFO start phase.
param-hexa-phase = Phase

# hexa: LFO output level, also as a modulation target.
param-hexa-amount = Menge

# hexa: the source of a modulation route.
param-hexa-source = Quelle

# hexa: the second source scaling a route's depth.
param-hexa-via = Via

# hexa: the target of a modulation route.
param-hexa-target = Ziel

# hexa: the depth of a modulation route.
param-hexa-depth = Tiefe

# hexa: filter slope.
param-hexa-slope = Flanke

# hexa: the distortion's low-pass.
param-hexa-tone = Tone

# hexa: the bitcrusher's resolution.
param-hexa-bits = Bits

# hexa: EQ low shelf gain.
param-hexa-eq-low = Low

# hexa: EQ low shelf corner.
param-hexa-eq-low-freq = Low Freq

# hexa: EQ mid peak gain.
param-hexa-eq-mid = Mid

# hexa: EQ mid peak centre.
param-hexa-eq-mid-freq = Mid Freq

# hexa: EQ mid peak width.
param-hexa-eq-q = Q

# hexa: EQ high shelf gain.
param-hexa-eq-high = High

# hexa: EQ high shelf corner.
param-hexa-eq-high-freq = High Freq

# hexa: how much darker delay echoes or the reverb tail get.
param-hexa-damping = Dämpfung

# hexa: an effect's position in the chain.
param-hexa-position = Position

# hexa: output level after all effects.
param-hexa-fx-level = FX-Pegel

# hexa: a parameter `$name` of LFO `$n`.
param-hexa-lfo = { $name } LFO { $n }

# hexa: a parameter `$name` of modulation envelope `$n`.
param-hexa-env = { $name } Mod { $n }

# hexa: a parameter `$name` of modulation route `$n`.
param-hexa-route = { $name } Route { $n }

# hexa: a parameter `$name` of the voice filter.
param-hexa-filter = Filter { $name }

# hexa: a parameter `$name` of effect `$effect`.
param-hexa-fx = { $effect } { $name }

# hexa: an operator's level as a modulation target.
param-hexa-level = Level

# hexa: an operator's pitch as a modulation target.
param-hexa-pitch = Tonhöhe

# hexa: the depth towards operator `$n` as a modulation target.
param-hexa-depth-to = Tiefe → Op { $n }

# hexa: operator `$n` as a group of modulation targets.
label-hexa-op = Op { $n }

# hexa: LFO `$n`, as a modulation source and as a group of targets.
label-hexa-lfo = LFO { $n }

# hexa: modulation envelope `$n`, as a source and as a group of targets.
label-hexa-env = Hüllkurve { $n }

# hexa: the voice filter as a group of modulation targets.
label-hexa-filter = Filter

# hexa: the global modulation targets (volume, tune, balance, glide) as a group.
label-hexa-global = Global

# hexa: an operator's envelope stages as a group of modulation targets.
label-hexa-op-envelope = Hüllkurve

# hexa: LFOs `$first` to `$last` as a group of modulation sources and targets.
label-hexa-lfo-range = LFO { $first }–{ $last }

# hexa: modulation envelopes `$first` to `$last` as a group of sources and targets.
label-hexa-env-range = Hüllkurve { $first }–{ $last }

# hexa: the title of the modulation matrix.
label-hexa-modulation = Modulation

# hexa: modulation route `$n`, a row of the matrix.
label-hexa-route = Route { $n }

# hexa: what a screen reader says about a route after its name: source, via (the part in
# brackets is left out without one), target and depth („Velocity → Op 2 · Level, +45 %“).
label-hexa-route-text = { $source }[ über { $via }] → { $target }, { $depth }

# hexa (#460): the title of the FM routing grid with the algorithm its routing matches, a number or „Frei“.
label-hexa-routing = FM-Routing · Algorithmus { $algorithm }

# hexa (#460): a column title of the FM routing grid, the operator `$n` the row modulates.
label-hexa-routing-to = →{ $n }

# hexa (#460): the column title of the FM routing grid for whether the row's operator is audible.
label-hexa-routing-out = OUT

# hexa (#460): the accessible name of a route in the FM routing grid, operator `$modulator` („Op 2“) modulates `$target` („Op 1“).
label-hexa-routing-route = { $modulator } → { $target }

# hexa (#460): the accessible name of an operator's feedback in the FM routing grid, `$op` the operator („Op 6“).
label-hexa-routing-feedback = Feedback { $op }

# hexa (#460): the mark of a feedback cell in the FM routing grid, before its value („FB 20“).
label-hexa-routing-feedback-mark = FB

# hexa (#460): the accessible name of the switch in the FM routing grid that makes operator `$op` („Op 1“) audible.
label-hexa-routing-output = { $op } hörbar

# hexa: accessible description of the voice filter's curve.
label-hexa-filter-description = Frequenzgang des Filters mit Cutoff und Resonanz über dem Spektrum des gefilterten Klangs

# hexa: the distortion effect.
label-hexa-distortion = Distortion

# hexa: the bitcrusher effect.
label-hexa-bitcrusher = Bitcrusher

# hexa: the EQ effect.
label-hexa-eq = EQ

# hexa: the chorus effect.
label-hexa-chorus = Chorus

# hexa: the delay effect.
label-hexa-delay = Delay

# hexa: the reverb effect.
label-hexa-reverb = Hall

# hexa: a modulation target `$name` in group `$group` („Op 2 · Level“).
choice-hexa-target = { $group } · { $name }

# hexa: no modulation source or target (an empty route).
choice-hexa-none = —

# hexa: the entry of a source or target menu that empties the route.
choice-hexa-none-menu = — (keine)

# hexa modulation source.
choice-hexa-velocity = Velocity

# hexa modulation source: the played key.
choice-hexa-key-track = Keytrack

# hexa modulation source.
choice-hexa-aftertouch = Aftertouch

# hexa modulation source.
choice-hexa-mod-wheel = Modrad

# hexa modulation source.
choice-hexa-pitch-bend = Pitchbend

# hexa modulation source: a random value per note.
choice-hexa-random = Random

# hexa voice mode.
choice-hexa-voice-poly = Poly

# hexa voice mode.
choice-hexa-voice-mono = Mono

# hexa voice mode.
choice-hexa-voice-legato = Legato

# hexa pitch mode: a multiple of the note.
choice-hexa-pitch-ratio = Ratio

# hexa pitch mode: the note transposed.
choice-hexa-pitch-semitone = Halbton

# hexa pitch mode: a fixed frequency.
choice-hexa-pitch-frequency = Hz

# hexa operator and LFO waveform.
choice-hexa-wave-sine = Sinus

# hexa operator and LFO waveform.
choice-hexa-wave-triangle = Dreieck

# hexa operator waveform.
choice-hexa-wave-saw = Säge

# hexa operator and LFO waveform.
choice-hexa-wave-square = Rechteck

# hexa operator waveform: the positive half of a sine.
choice-hexa-wave-half = Halbsinus

# hexa operator waveform.
choice-hexa-wave-noise = Rauschen

# hexa LFO waveform.
choice-hexa-lfo-saw-up = Säge auf

# hexa LFO waveform.
choice-hexa-lfo-saw-down = Säge ab

# hexa LFO waveform: a new random value every period.
choice-hexa-lfo-sample-hold = S&H

# hexa LFO waveform: random values without steps.
choice-hexa-lfo-smooth-random = Smooth Random

# hexa operator type.
choice-hexa-type-oscillator = Oszillator

# hexa operator and filter type.
choice-hexa-low-pass = Tiefpass

# hexa operator and filter type.
choice-hexa-high-pass = Hochpass

# hexa operator and filter type.
choice-hexa-band-pass = Bandpass

# hexa filter type.
choice-hexa-notch = Notch

# hexa FM mode: phase modulation.
choice-hexa-fm-phase = Phase

# hexa FM mode: linear frequency modulation.
choice-hexa-fm-linear = Linear

# hexa FM mode.
choice-hexa-fm-pulse-width = Pulsbreite

# hexa FM mode: hard sync.
choice-hexa-fm-sync = Sync

# hexa FM mode: ring modulation.
choice-hexa-fm-ring = Ring

# hexa distortion type.
choice-hexa-dist-soft = Weich

# hexa distortion type.
choice-hexa-dist-hard = Hart

# hexa distortion type: a wavefolder.
choice-hexa-dist-fold = Fold

# hexa delay mode: echoes on both sides.
choice-hexa-delay-stereo = Stereo

# hexa: an effect's position in the chain („Pos. 3“).
value-hexa-position = Pos. { $n }

# hexa card, page 1.
page-hexa-operators = Operatoren

# hexa card, page 2.
page-hexa-sound = Klang

# hexa card, page 3.
page-hexa-envelopes = Hüllkurven

# hexa card, page 4: the page with the modulation matrix.
page-hexa-matrix = Matrix

# hexa card, page 5: the page with the master effects.
page-hexa-effects = Effekte

# Title of hexa's envelope graph while it shows the envelope of operator `$op`.
graph-title-hexa-amp = Op { $op } · Amplitude

# Title of hexa's envelope graph while it shows modulation envelope `$n`.
graph-title-hexa-mod-env = Mod { $n } · Hüllkurve

# Accessible description of hexa's envelope graph.
graph-description-hexa-envelope = Hüllkurve des gewählten Operators oder der gewählten Modulationshüllkurve.

# Accessible description of hexa's LFO graph.
graph-description-hexa-lfo = Form des gewählten LFOs mit Delay und Fade.

# hexa card: the dropdown choosing the envelope the envelope page shows.
label-hexa-envelope-view = Hüllkurve

# hexa card: the dropdown choosing the LFO the envelope page shows.
label-hexa-lfo-view = LFO

# hexa card: heading of the operator envelopes in the envelope dropdown.
label-hexa-heading-operators = Operatoren

# hexa card: heading of the modulation envelopes in the envelope dropdown.
label-hexa-heading-modulation = Modulation

# hexa card: modulation envelope `$n` in the envelope dropdown („Mod 3“).
label-hexa-mod-env = Mod { $n }

# hexa card: the label of LFO parameter `$name` under its knob on the envelope page, where the
# dropdown names the LFO („LFO-Delay“).
label-hexa-lfo-control = LFO-{ $name }

# hexa card: the label of the LFO amount under its knob on the envelope page (shorter in English
# than `label-hexa-lfo-control` with the amount, which does not fit).
label-hexa-lfo-amount = LFO-Menge

## EQ (`internal/eq.rs`).

# EQ output gain.
param-eq-out = Ausgang

# EQ: band switch; `$n` is the band number.
param-eq-band-on = Band { $n } an

# EQ: filter type of a band; `$n` is the band number.
param-eq-band-type = Typ { $n }

# EQ: frequency of a band; `$n` is the band number.
param-eq-band-freq = Frequenz { $n }

# EQ: gain of a band; `$n` is the band number.
param-eq-band-gain = Gain { $n }

# EQ: Q of a band; `$n` is the band number.
param-eq-band-q = Q { $n }

# EQ and hexa's voice filter: live spectrum switch.
param-analyse = Analyse

# EQ band type: low cut.
choice-eq-type-low-cut = LC

# EQ band type, short for the narrow switch of the card: low cut.
choice-eq-type-low-cut-short = LC

# EQ band type: low shelf.
choice-eq-type-low-shelf = LS

# EQ band type, short for the narrow switch of the card: low shelf.
choice-eq-type-low-shelf-short = LS

# EQ band type: bell (German „Glocke“).
choice-eq-type-bell = Gl.

# EQ band type, short for the narrow switch of the card: bell.
choice-eq-type-bell-short = Gl.

# EQ band type: high shelf.
choice-eq-type-high-shelf = HS

# EQ band type, short for the narrow switch of the card: high shelf.
choice-eq-type-high-shelf-short = HS

# EQ band type: high cut.
choice-eq-type-high-cut = HC

# EQ band type, short for the narrow switch of the card: high cut.
choice-eq-type-high-cut-short = HC

## Delay (`internal/delay.rs`). The note values (1/8, 1/4T …) are notation and stay in code.

# Delay: ping-pong switch.
param-delay-ping-pong = Ping-Pong

# Delay: note value of the tempo sync.
param-delay-note = Notenwert

## Hall / Reverb (`internal/hall.rs`).

# Reverb: room size in metres.
param-hall-size = Größe

# Reverb: damping frequency.
param-hall-damping = Dämpfung

# Reverb: modulation depth (short, a knob label).
param-hall-modulation = Modul.

# Reverb: the room character.
param-hall-room = Raum

# Reverb: freeze switch.
param-hall-freeze = Einfrieren

# Reverb: wet signal only.
param-hall-wet-only = Nur Hall

# Reverb room: smallest.
choice-hall-room-chamber = Zimmer

# Reverb room: medium.
choice-hall-room-hall = Halle

# Reverb room: largest.
choice-hall-room-church = Kirche

## Limiter (`internal/limiter.rs`).

# Limiter: input gain.
param-limiter-gain = Eingang

## presse (`internal/presse.rs`).

# Compressor: knee width.
param-presse-knee = Knie

# Compressor: level detector.
param-presse-detector = Detektor

# Compressor: sidechain high-pass.
param-presse-sc-hpf = SC-HP

# Compressor: listen to the sidechain.
param-presse-sc-listen = SC hören

# Compressor: auto release (short).
param-presse-auto-release = Auto-Rel.

# Compressor: auto makeup (short).
param-presse-auto-makeup = Auto-Mkp.

## Arpeggiator (`internal/arpeggiator.rs`). The rates (1/8, 1/16T …) are notation and stay in code.

# Arpeggiator: pattern mode.
param-arp-pattern = Muster

# Arpeggiator: octave count.
param-arp-octaves = Oktaven

# Arpeggiator: latch the held keys.
param-arp-hold = Halten

# Arpeggiator pattern: upwards.
choice-arp-up = Auf

# Arpeggiator pattern: downwards.
choice-arp-down = Ab

# Arpeggiator pattern: up and down.
choice-arp-up-down = Auf/Ab

# Arpeggiator pattern: random order.
choice-arp-random = Zufall

# Arpeggiator pattern: in the order the keys went down.
choice-arp-as-played = Gespielt

## Tonleiter / Scale (`internal/tonleiter.rs`). Note names C D E F G A B are the same in every language.

# Scale: the root note.
param-scale-root = Grundton

# Scale: the scale type.
param-scale-scale = Tonleiter

# Scale type.
choice-scale-major = Dur

# Scale type.
choice-scale-minor = Moll

# Scale type.
choice-scale-harmonic-minor = Harmonisch Moll

# Scale type.
choice-scale-melodic-minor = Melodisch Moll

# Scale type.
choice-scale-dorian = Dorisch

# Scale type.
choice-scale-phrygian = Phrygisch

# Scale type.
choice-scale-lydian = Lydisch

# Scale type.
choice-scale-mixolydian = Mixolydisch

# Scale type.
choice-scale-locrian = Lokrisch

# Scale type.
choice-scale-pentatonic-major = Pentatonik Dur

# Scale type.
choice-scale-pentatonic-minor = Pentatonik Moll

# Scale type.
choice-scale-blues = Blues

# Scale type.
choice-scale-whole-tone = Ganzton

# Scale type.
choice-scale-chromatic = Chromatisch

# Scale: a key outside the scale becomes the nearest allowed one.
choice-scale-mode-nearest = Nächster Ton

# Scale: a key outside the scale moves up.
choice-scale-mode-up = Aufwärts

# Scale: a key outside the scale moves down.
choice-scale-mode-down = Abwärts

# Scale: a key outside the scale is dropped.
choice-scale-mode-filter = Filtern

## Sampler (`sampler/mod.rs`); the number of the pad is appended where the name says `$pad`.

# Sampler: tuning of the whole kit.
param-sampler-kit-tune = Kit-Tune

# Sampler: the selected pad follows the MIDI input.
param-sampler-follow = Pad folgt Eingang

# Sampler: sample start of pad `$pad`.
param-sampler-start = Start { $pad }

# Sampler: sample end of pad `$pad`.
param-sampler-end = Ende { $pad }

# Sampler: playback mode of pad `$pad`.
param-sampler-mode = Modus { $pad }

# Sampler: tuning of pad `$pad`.
param-sampler-tune = Tune { $pad }
param-sampler-card-tune = Tune

# Sampler: decay of pad `$pad`.
param-sampler-decay = Decay { $pad }

# Sampler: drive of pad `$pad`.
param-sampler-drive = Drive { $pad }

# Sampler: pan of pad `$pad`.
param-sampler-pan = Pan { $pad }

# Sampler: level of pad `$pad`.
param-sampler-level = Pegel { $pad }

# Sampler: mute of pad `$pad`.
param-sampler-mute = Mute { $pad }

# Sampler: solo of pad `$pad`.
param-sampler-solo = Solo { $pad }

# Sampler: choke group of pad `$pad`.
param-sampler-choke = Choke { $pad }

# Sampler pad mode: plays to the end.
choice-sampler-mode-one-shot = 1×

# Sampler pad mode: plays while the key is held.
choice-sampler-mode-gate = Gate

# Title of the Sampler's waveform graph; `$pad` is the placeholder of the selected pad.
graph-title-sampler-pad = Pad { $pad }

## volt (`internal/volt/`).

# volt: waveform of oscillator A.
param-volt-osc-a = Osz A

# volt: waveform of oscillator B.
param-volt-osc-b = Osz B

# volt: pulse width of oscillator A.
param-volt-width-a = Breite A

# volt: pulse width of oscillator B.
param-volt-width-b = Breite B

# volt: octave of oscillator B.
param-volt-b-oct = B Okt.

# volt: fine tune of oscillator B.
param-volt-b-fine = B Fein

# volt: balance of oscillator A and B.
param-volt-osc-mix = Mix A/B

# volt: noise level.
param-volt-noise = Rauschen

# volt: high-pass frequency.
param-volt-hp = HP

# volt: how far the filter envelope moves the cutoff.
param-volt-env-amount = Hk. Menge

# volt: LFO waveform.
param-volt-lfo-shape = Form

# volt: LFO divider when synced to the tempo.
param-volt-lfo-div = Teiler

# volt matrix: source of slot `$n`.
param-volt-source = Quelle { $n }

# volt matrix: destination of slot `$n`.
param-volt-target = Ziel { $n }

# volt matrix: amount of slot `$n`.
param-volt-amount = Menge { $n }

# volt: velocity to filter envelope amount.
param-volt-vel-filter = Vel → Hk.

# volt: mod wheel to vibrato.
param-volt-wheel-vib = Rad → Vibr.

# volt: channel pressure to cutoff.
param-volt-at-cut = Druck→Cut

# volt: glide only between legato notes.
param-volt-glide-legato = Glide Legato

# volt: number of voices.
param-volt-voices = Stimmen

# volt: octave shift.
param-volt-octave = Okt.

# volt: envelope attack (one letter).
param-volt-envelope-a = A

# volt: envelope decay (one letter).
param-volt-envelope-d = D

# volt: envelope sustain (one letter).
param-volt-envelope-s = S

# volt: envelope release (one letter).
param-volt-envelope-r = R

# Waveform.
choice-volt-wave-sine = Sinus

# Waveform.
choice-volt-wave-triangle = Dreieck

# Waveform.
choice-volt-wave-saw = Säge

# Waveform.
choice-volt-wave-square = Rechteck

# LFO shape: sample and hold.
choice-volt-lfo-random = Zufall

# LFO shape: smoothed random.
choice-volt-lfo-smooth = Glatt

# LFO divider.
choice-volt-div-4-bars = 4 Takte

# LFO divider.
choice-volt-div-2-bars = 2 Takte

# LFO divider.
choice-volt-div-1-bar = 1 Takt

# volt matrix source: the third envelope.
choice-volt-source-env3 = Hk. 3

# volt matrix source: mod wheel.
choice-volt-source-wheel = Modrad

# volt matrix source: channel pressure.
choice-volt-source-pressure = Druck

# volt matrix destination.
choice-volt-dest-pitch = Tonhöhe

# volt matrix destination.
choice-volt-dest-pitch-b = Osz B Tonhöhe

# volt matrix destination.
choice-volt-dest-lfo1-rate = LFO 1 Rate

# volt matrix destination.
choice-volt-dest-lfo2-rate = LFO 2 Rate

# volt card, page 1.
page-volt-sound = Klang

# volt card, page 2.
page-volt-envelopes = Hüllkurven

# volt card, page 3.
page-volt-matrix = Matrix

# Name above the envelope switch on volt's page 2.
label-volt-envelope = Hüllkurve

# Name above the LFO switch on volt's page 2.
label-volt-lfo = LFO

# Title of volt's envelope graph; `$name` is the name of the chosen envelope.
graph-title-volt-envelope = { $name }-Hk.

# General sampler
param-general-sampler-start = Start
param-general-sampler-end = Ende
param-general-sampler-fade-in = Einblendung
param-general-sampler-fade-out = Ausblendung
param-general-sampler-mode = Wiedergabe
param-general-sampler-direction = Richtung
param-general-sampler-forward = Vorwärts
param-general-sampler-reverse = Rückwärts
param-general-sampler-root = Grundton
param-general-sampler-slices = Slices
param-general-sampler-coarse = Grob
param-general-sampler-fine = Fein
param-general-sampler-sync = Tempo-Sync
param-general-sampler-source-bpm = Quelltempo (BPM)
param-general-sampler-gain = Pegel
param-general-sampler-pan = Panorama
param-general-sampler-attack = Attack
param-general-sampler-decay = Decay
param-general-sampler-sustain = Sustain
param-general-sampler-release = Release
param-general-sampler-filter = Filter
param-general-sampler-off = Aus
param-general-sampler-low-pass = Tiefpass
param-general-sampler-high-pass = Hochpass
param-general-sampler-band-pass = Bandpass
param-general-sampler-cutoff = Grenzfrequenz
param-general-sampler-resonance = Resonanz
param-general-sampler-filter-env = Hüllkurve
param-general-sampler-filter-decay = Filterabkl.
param-general-sampler-lfo-shape = LFO-Form
param-general-sampler-sine = Sinus
param-general-sampler-triangle = Dreieck
param-general-sampler-saw-up = Aufsteigender Sägezahn
param-general-sampler-saw-down = Absteigender Sägezahn
param-general-sampler-square = Rechteck
param-general-sampler-sample-hold = Sample & Hold
# General-Sampler LFO shape: from one random value to the next without steps.
param-general-sampler-smooth-random = Glatter Zufall
param-general-sampler-lfo-rate = LFO-Frequenz
param-general-sampler-lfo-target = LFO-Ziel
param-general-sampler-lfo-depth = LFO-Stärke
param-general-sampler-velocity-target = Velocity-Ziel
param-general-sampler-velocity-depth = Velocity-Stärke
param-general-sampler-pitch = Tonhöhe

## surf (`bundled-devices/surf/`), the wavetable instrument (#107). Oscillator B's octave and fine tune are volt's.

# surf: the wavetable of oscillator A.
param-surf-table-a = Tabelle A

# surf: the wavetable of oscillator B.
param-surf-table-b = Tabelle B

# surf: the position in the table of oscillator A; also a matrix destination.
param-surf-position-a = Position A

# surf: the position in the table of oscillator B; also a matrix destination.
param-surf-position-b = Position B

# surf: octave of oscillator A.
param-surf-a-oct = A Okt.

# surf: fine tune of oscillator A.
param-surf-a-fine = A Fein

# surf: the name above the switch between oscillator A and B.
label-surf-osc = Oszillator

# surf: factory wavetable.
choice-surf-table-basic = Grundformen

# surf: factory wavetable.
choice-surf-table-pulse = Pulsbreite

# surf: factory wavetable.
choice-surf-table-sync = Sync

# surf: factory wavetable.
choice-surf-table-harmonics = Obertöne

# surf: factory wavetable.
choice-surf-table-odd-even = Ungerade–Gerade

# surf: factory wavetable.
choice-surf-table-organ = Orgel

# surf: factory wavetable.
choice-surf-table-vowels = Vokale

# surf: factory wavetable.
choice-surf-table-choir = Chor

# surf: factory wavetable.
choice-surf-table-fm = FM

# surf: factory wavetable.
choice-surf-table-fold = Falten

# surf: factory wavetable.
choice-surf-table-bits = Bits

# surf: factory wavetable.
choice-surf-table-comb = Kamm

# surf: factory wavetable.
choice-surf-table-glass = Glas

# surf: factory wavetable.
choice-surf-table-hollow = Hohl

# surf: factory wavetable.
choice-surf-table-resonance = Resonanz

# surf: factory wavetable.
choice-surf-table-random = Zufall

## pixel (`bundled-devices/pixel/`), the chiptune instrument (#419). The note values (1/16, 1/8T …) are notation and stay in code.

# pixel: the oscillator's shape (also the vibrato's shape).
param-pixel-shape = Form

# pixel: shape choice.
choice-pixel-shape-pulse = Puls

# pixel: shape choice (also a vibrato shape).
choice-pixel-shape-triangle = Dreieck

# pixel: shape choice, the drawn wave.
choice-pixel-shape-custom = Eigene

# pixel: shape choice.
choice-pixel-shape-noise = Rauschen

# pixel: pulse width of the pulse shape.
param-pixel-pulse-width = Pulsbreite

# pixel: noise mode.
param-pixel-noise = Rauschen

# pixel: noise mode choice, the long LFSR.
choice-pixel-noise-long = Lang

# pixel: noise mode choice, the short LFSR loop.
choice-pixel-noise-short = Kurz

# pixel: the chip character of the output stage.
param-pixel-chip = Chip

# pixel: chip character.
choice-pixel-chip-clean = Rein

# pixel: chip character (a kind of machine, never a brand).
choice-pixel-chip-console = Konsole

# pixel: chip character (a kind of machine, never a brand).
choice-pixel-chip-handheld = Handheld

# pixel: chip character (a kind of machine, never a brand).
choice-pixel-chip-home = Heimcomputer

# pixel: band-limited steps on or off.
param-pixel-smooth = Glätten

# pixel: bit depth of the chip stage.
param-pixel-bits = Bits

# pixel: low pass of the chip stage.
param-pixel-lowpass = Tiefpass

# pixel: octave offset.
param-pixel-octave = Oktave

# pixel: semitone offset.
param-pixel-semitone = Halbton

# pixel: fine tuning in cents.
param-pixel-fine = Fein

# pixel: the sequence switch; also the name of one step sequence.
label-pixel-sequence = Sequenz

# pixel: sequence switch entry, the volume sequence (short).
choice-pixel-seq-vol = Lautst.

# pixel: sequence switch entry, the arpeggio sequence.
choice-pixel-seq-arp = Arpeggio

# pixel: sequence switch entry, the coarse pitch sequence.
choice-pixel-seq-pitch = Tonhöhe

# pixel: sequence switch entry, the fine pitch sequence.
choice-pixel-seq-fine = Fein

# pixel: sequence switch entry, the shape sequence.
choice-pixel-seq-shape = Form

# pixel: sequence switch entry, the pulse-width sequence (short).
choice-pixel-seq-pw = Pulsbr.

# pixel: a sequence plays.
param-pixel-seq-on = An

# pixel: a sequence's length in steps.
param-pixel-seq-length = Länge

# pixel: a sequence's loop start step.
param-pixel-seq-loop = Schleife

# pixel: a sequence's loop end step (follows „Schleife“).
param-pixel-seq-loop-end = bis

# pixel: a sequence's release step.
param-pixel-seq-release = Freigabe

# pixel: a sequence's steps per second.
param-pixel-seq-tempo = Tempo

# pixel: the note value of a synced sequence step or vibrato cycle.
param-pixel-div = Notenwert

# pixel: the amount of the volume, pitch and fine sequences.
param-pixel-amount = Menge

# pixel: sequence mode, values relative to the played note.
choice-pixel-mode-offset = Versatz

# pixel: arpeggio mode, absolute notes (drums).
choice-pixel-mode-fixed = Fest

# pixel: pitch and fine mode, the running sum of the steps.
choice-pixel-mode-cumulative = Summiert

# pixel: voice mode.
choice-pixel-voice-poly = Poly

# pixel: voice mode.
choice-pixel-voice-mono = Mono

# pixel: voice mode, one channel cycling through the held notes.
choice-pixel-voice-chip-arp = Chip-Arp

# pixel: number of voices in Poly mode.
param-pixel-voices = Stimmen

# pixel: legato in Mono mode.
param-pixel-legato = Legato

# pixel: a new note restarts the sequences.
param-pixel-retrigger = Neu starten

# pixel: order of the chip arpeggio.
param-pixel-order = Reihenfolge

# pixel: chip arpeggio order choice.
choice-pixel-order-up = Aufwärts

# pixel: chip arpeggio order choice.
choice-pixel-order-down = Abwärts

# pixel: chip arpeggio order choice, in the order the keys went down.
choice-pixel-order-played = Gespielt

# pixel: rate of the chip arpeggio.
param-pixel-arp-rate = Arp-Tempo

# pixel: the chip arpeggio follows the tempo.
param-pixel-arp-sync = Arp Sync

# pixel: note value of the synced chip arpeggio.
param-pixel-arp-div = Arp-Wert

# pixel: detune of the second channel (Duo).
param-pixel-duo = Duo

# pixel: mod wheel to vibrato depth.
param-pixel-wheel-vib = Rad→Vib.

# pixel: pressure to vibrato depth.
param-pixel-press-vib = Druck→Vib.

# pixel: pressure to volume.
param-pixel-press-vol = Druck→Vol.

# pixel: mod wheel to chip arpeggio rate.
param-pixel-wheel-arp = Rad→Arp

# pixel: vibrato shape choice.
choice-pixel-vib-sine = Sinus

# pixel: vibrato shape choice.
choice-pixel-vib-square = Rechteck

# pixel: vibrato shape choice, a triangle in steps.
choice-pixel-vib-steps = Stufen

# pixel: vibrato depth.
param-pixel-depth = Tiefe

# pixel: vibrato delay after the note starts.
param-pixel-delay = Verzög.

# pixel: page with oscillator, chip stage and output.
page-pixel-sound = Klang

# pixel: page with the step sequences.
page-pixel-sequences = Sequenzen

# pixel: page with voice modes and vibrato.
page-pixel-play = Spiel

## pixel editor (#421): templates, step rows and graphs.

# pixel: the menu that loads a ready-made sequence or wave (an action, not a parameter).
label-pixel-template = Vorlage

# pixel: volume template, a short pluck.
choice-pixel-template-pluck = Zupfen

# pixel: volume template, a long decay.
choice-pixel-template-decay = Abklingen

# pixel: volume template, an accent that holds.
choice-pixel-template-hold = Halten

# pixel: volume template, a looped tremolo.
choice-pixel-template-tremolo = Tremolo

# pixel: volume template, echoes after the key is released.
choice-pixel-template-echo = Echo

# pixel: volume template, a slow swell.
choice-pixel-template-swell = Anschwellen

# pixel: arpeggio template, a major triad.
choice-pixel-template-major = Dur

# pixel: arpeggio template, a minor triad.
choice-pixel-template-minor = Moll

# pixel: arpeggio template, a major seventh chord.
choice-pixel-template-major-7 = Dur 7

# pixel: arpeggio template, the note and its octave.
choice-pixel-template-octave = Oktave

# pixel: arpeggio template, the note and its fifth.
choice-pixel-template-fifth = Quinte

# pixel: pitch template, a falling sweep.
choice-pixel-template-drop = Fallen

# pixel: pitch template, a rising sweep.
choice-pixel-template-rise = Steigen

# pixel: fine template, a looped wobble.
choice-pixel-template-wobble = Wackeln

# pixel: shape template, noise then triangle.
choice-pixel-template-kick = Kick

# pixel: shape template, triangle then noise.
choice-pixel-template-snare = Snare

# pixel: pulse width template, a looped sweep through the widths.
choice-pixel-template-sweep = Durchlauf

# pixel: wave template.
choice-pixel-template-saw = Sägezahn

# pixel: wave template.
choice-pixel-template-sine = Sinus

# pixel: wave template, drawbar-like harmonics.
choice-pixel-template-organ = Orgel

# pixel: wave template.
choice-pixel-template-bass = Bass

# pixel: wave template.
choice-pixel-template-bell = Glocke

# pixel: wave template, a triangle in four steps.
choice-pixel-template-steps = Stufen

# pixel: row of the shape sequence (sheet 03), at most four characters.
label-pixel-row-pulse = Puls

# pixel: row of the shape sequence.
label-pixel-row-triangle = Dre

# pixel: row of the shape sequence, the drawn wave.
label-pixel-row-custom = Eig

# pixel: row of the shape sequence, long noise.
label-pixel-row-noise-long = R L

# pixel: row of the shape sequence, short noise.
label-pixel-row-noise-short = R K

# pixel: title of the wave graph; the host appends the shape („Welle · Puls“).
graph-title-pixel-wave = Welle

# pixel: title of the chip stage graph; the host appends the character.
graph-title-pixel-chip = Chip

# pixel: title of the step editor, $seq is the selected sequence.
graph-title-pixel-sequence = Sequenz · { $seq }

# pixel: title of the vibrato graph; the host appends the shape.
graph-title-pixel-vibrato = Vibrato

# pixel: accessible description of the wave graph.
label-pixel-wave-description = Eine Periode der Welle, 32 Proben mit 16 Stufen

# pixel: accessible description of the chip stage graph.
label-pixel-chip-description = Ein Sinus durch Bits und Rate der Chip-Stufe

# pixel: accessible description of the step editor.
label-pixel-sequence-description = Schrittwerte der gewählten Sequenz

# pixel: accessible description of the vibrato graph.
label-pixel-vibrato-description = Vibratoform mit Verzögerung und Einblenden

## kessel (`crates/bundled-devices/kessel/`).

# kessel: a parameter's full name for automation and the parameter list, $part is the part („Bassdrum“, „Tom 2“), $name the parameter's name on the card.
param-kessel-qualified = { $part } { $name }

# kessel: model switch of a part (acoustic or analog).
param-kessel-model = Modell

# kessel: tuning of a part in semitones.
param-kessel-tuning = Stimmung

# kessel: level of a part.
param-kessel-level = Pegel

# kessel: diameter of a drum in inches.
param-kessel-size = Größe

# kessel: how far the pitch falls after a hard hit.
param-kessel-pitch-drop = Tonabfall

# kessel: thickness of the batter head.
param-kessel-head = Fellstärke

# kessel: the kick's resonant head (closed, ported, none).
param-kessel-reso-head = Resonanzfell

# kessel: tuning of the kick's resonant head against the batter head.
param-kessel-reso-tuning = Reso-Stimmung

# kessel: damping of a drum head.
param-kessel-damping = Dämpfung

# kessel: level of the kick's shell resonances.
param-kessel-shell-resonance = Kesselklang

# kessel: material of the snare shell.
param-kessel-shell = Kessel

# kessel: the kick's beater (felt, wood, plastic).
param-kessel-beater = Schlägel

# kessel: where the stick or beater hits, from the center to the edge.
param-kessel-strike = Anschlagpunkt

# kessel: distance of the close microphone.
param-kessel-mic = Mikrofon

# kessel: snare depth in inches; also the depth of an analog pitch envelope.
param-kessel-depth = Tiefe

# kessel: level of the snare head's upper modes.
param-kessel-overtones = Obertöne

# kessel: tension of the snare wires.
param-kessel-wire-tension = Teppichspannung

# kessel: amount of the snare wires' buzz.
param-kessel-wires = Teppich

# kessel: ring of the snare rim on rimshots and cross-sticks.
param-kessel-rim-tone = Reifenklang

# kessel: weight of the stick.
param-kessel-stick = Stockgewicht

# kessel: number of clappers.
param-kessel-hands = Hände

# kessel: timing spread of the clappers or bursts; also the frequency spread of an analog cymbal.
param-kessel-spread = Streuung

# kessel: the cavity between the palms, from darker to brighter.
param-kessel-cavity = Hohlraum

# kessel: click of the analog kick.
param-kessel-click = Klick

# kessel: decay of a part.
param-kessel-decay = Abklingen

# kessel: saturation of the analog kick.
param-kessel-drive = Sättigung

# kessel: tone filter of the analog kick.
param-kessel-tone = Ton

# kessel: frequency ratio of the analog snare's two resonators.
param-kessel-interval = Intervall

# kessel: noise level of an analog part.
param-kessel-noise = Rauschen

# kessel: decay of the analog snare's noise.
param-kessel-noise-decay = Rauschabklingen

# kessel: brightness of a part.
param-kessel-brightness = Helligkeit

# kessel: how far the hi-hat opens on an open hit.
param-kessel-opening = Öffnung

# kessel: foot pressure on the closed hi-hat.
param-kessel-pressure = Druck

# kessel: level of the hi-hat pedal chick.
param-kessel-pedal = Pedal

# kessel: closed hi-hat played with the stick tip or its shoulder.
param-kessel-tip = Spitze–Schaft

# kessel: decay of the analog hi-hat's closed sound.
param-kessel-closed = Zu

# kessel: decay of the analog hi-hat's open sound.
param-kessel-open = Offen

# kessel: level of the ride bell.
param-kessel-bell = Glocke

# kessel: sizzle of the ride's rivets.
param-kessel-rivets = Nieten

# kessel: tuning of the whole kit.
param-kessel-kit-tuning = Kit-Stimmung

# kessel: how strongly velocity changes the strike force.
param-kessel-dynamics = Dynamik

# kessel: stereo image from the drummer's or the audience's side.
param-kessel-perspective = Perspektive

# kessel: level of the overhead microphones.
param-kessel-overheads = Overheads

# kessel: level of the kit room.
param-kessel-room = Raum

# kessel: size of the kit room.
param-kessel-room-size = Raumgröße

# kessel: model switch, the acoustic model.
choice-kessel-model-acoustic = Akustisch

# kessel: model switch, the analog circuit.
choice-kessel-model-analog = Analog

# kessel: the kick's two-operator phase modulation model and its controls.
choice-kessel-model-fm = FM
label-kessel-fm-ratio = Verhältnis
label-kessel-fm-modulation = Modulation
label-kessel-fm-mod-decay = Modulationsabklingen
label-kessel-fm-feedback = Rückkopplung
label-kessel-card-fm-feedback = Feedback
label-kessel-card-fm-modulation = Mod.
label-kessel-card-fm-mod-decay = Mod-Zeit

# kessel: resonant head without a port.
choice-kessel-head-closed = Zu

# kessel: resonant head with a port.
choice-kessel-head-ported = Loch

# kessel: no resonant head.
choice-kessel-head-none = Ohne

# kessel: felt beater.
choice-kessel-beater-felt = Filz

# kessel: wooden beater.
choice-kessel-beater-wood = Holz

# kessel: plastic beater.
choice-kessel-beater-plastic = Kunststoff

# kessel: wooden snare shell.
choice-kessel-shell-wood = Holz

# kessel: brass snare shell.
choice-kessel-shell-brass = Messing

# kessel: steel snare shell.
choice-kessel-shell-steel = Stahl

# kessel: stereo image from the drummer's seat (hi-hat left).
choice-kessel-perspective-drummer = Drummer

# kessel: stereo image from the audience (hi-hat right).
choice-kessel-perspective-audience = Publikum

# kessel: page and tab of the kit bus.
page-kessel-kit = Kit

# kessel: page, tab and pad of the kick.
page-kessel-kick = Bassdrum

# kessel: page, tab and pad of the snare.
page-kessel-snare = Snare

# kessel: page, tab and pad of the hi-hat.
page-kessel-hats = Hi-Hat

# kessel: page, tab and pad of the three toms.
page-kessel-toms = Toms

# kessel: page, tab and pad of the ride.
page-kessel-ride = Ride

# kessel: page, tab and pad of the crash.
page-kessel-crash = Crash

# kessel: the switch above the toms page that picks tom 1, 2 or 3.
label-kessel-tom = Tom

# kessel: snare articulation and step row, the rimshot.
label-kessel-rimshot = Rimshot

# kessel: snare articulation and step row, the cross-stick.
label-kessel-cross-stick = Rimclick

# kessel: snare articulation and step row, the hand clap.
label-kessel-clap = Clap

# kessel: hi-hat articulation and step row, the pedal chick.
label-kessel-pedal = Pedal

# kessel: ride articulation and step row, the bell.
label-kessel-bell = Glocke

# kessel: the card's texts where a part's parameter name does not fit one cell (52 points of
# `type.device-label`); the full name stays in every other view (#580).
# kessel card: the overhead level on the kit page.
label-kessel-card-overheads = Overhead
# kessel card: the kit's sympathetic resonance and the analog hi-hat's resonance.
label-kessel-card-resonance = Resonanz
# kessel card: the kick's resonant head.
label-kessel-card-reso-head = Reso-Fell
# kessel card: the kick's resonant head tuning.
label-kessel-card-reso-tuning = Reso-Ton
# kessel card: the kick's shell ring.
label-kessel-card-shell-ring = Kesselton
# kessel card: the kick's microphone distance.
label-kessel-card-mic = Mikrofon
# kessel card: the strike point of kick, snare and toms.
label-kessel-card-strike = Anschlag
# kessel card: the snare wires' tension.
label-kessel-card-wire-tension = Spannung
# kessel card: the snare's rim tone.
label-kessel-card-rim-tone = Reifen
# kessel card: the stick weight on the snare.
label-kessel-card-stick = Stock
# kessel card: the analog snare's noise decay.
label-kessel-card-noise-decay = Ausklang
# kessel card: the brightness of a part.
label-kessel-card-brightness = Helligkeit
# kessel card: the analog clap's brightness.
label-kessel-card-clap-tone = Clap-Ton
# kessel card: the analog clap's decay.
label-kessel-card-clap-decay = Clap-Zeit
# kessel card: the hi-hat's stick part, tip to shoulder.
label-kessel-card-tip = Stockteil

## Forte
forte-model = Modell
forte-hardness = Härte
forte-wood = Holzanteil
forte-distance = Abstand
forte-position = Position
forte-character = Charakter
forte-age = Zustand
forte-dynamics = Dynamik
forte-curve = Kurve
forte-decay = Ausklang
forte-brightness = Brillanz
forte-resonance = Resonanz
forte-damper = Dämpfung
forte-noise = Geräusch
forte-release = Freigabe
forte-drive = Drive
forte-tone = Klang
forte-depth = Tiefe
forte-stereo = Stereo
forte-rate = Rate
forte-volume = Lautstärke
forte-mechanism = Mechanik
forte-amp = Verstärker
forte-tremolo = Tremolo
forte-hammer = Hammer
forte-bar = Klangstab
forte-reed = Zunge
forte-mute = Dämpfer
forte-pickup = Tonabnehmer
forte-strike = Anschlagen
forte-tine-model = Tine
forte-reed-model = Reed
forte-combo = Stereo-Combo

forte-left = L
forte-right = R
forte-upper-handle = Oberen Tonabnehmer verschieben
forte-lower-handle = Unteren Tonabnehmer verschieben
forte-handle = Tonabnehmer verschieben
forte-upright-model = Upright
forte-felt = Filz
forte-spread = Spreizung
forte-stiffness = Steifigkeit
forte-coupling = Kopplung
forte-body = Körper
forte-warmth = Wärme
forte-width = Breite
forte-tail = Nachklang
forte-strings = Saiten
forte-soundboard = Resonanzboden

## Pipe
pipe-manual = Manual
pipe-pedal = Pedal
pipe-tone = Klang
pipe-on = Ein
pipe-soft = Leise
pipe-caption-principal = Prinzipal
pipe-caption-octave = Oktave
pipe-caption-mixture = Mixtur
pipe-caption-nazard = Nasat
pipe-caption-tierce = Terz
pipe-caption-gamba = Gambe
pipe-caption-trumpet = Trompete
pipe-model = Modell
pipe-volume = Lautstärke
pipe-expression = Ausdruck
pipe-tuning = Stimmung
pipe-split = Teilung
pipe-touch = Anschlag
pipe-drawbar-16 = 16′
pipe-drawbar-5-1-3 = 5⅓′
pipe-drawbar-8 = 8′
pipe-drawbar-4 = 4′
pipe-drawbar-2-2-3 = 2⅔′
pipe-drawbar-2 = 2′
pipe-drawbar-1-3-5 = 1⅗′
pipe-drawbar-1-1-3 = 1⅓′
pipe-drawbar-1 = 1′
pipe-pedal-16 = Pedal 16′
pipe-pedal-8 = Pedal 8′
pipe-percussion = Perkussion
pipe-perc-harmonic = Harmonische
pipe-perc-soft = Perk. leise
pipe-perc-fast = Perk. schnell
pipe-scanner = Vibrato
pipe-click = Klick
pipe-leakage = Übersprechen
pipe-tab-16 = 16′
pipe-tab-8 = 8′
pipe-tab-4 = 4′
pipe-tab-2 = 2′
pipe-reed = Zunge
pipe-brightness = Helligkeit
pipe-vibrato-depth = Vibrato-Tiefe
pipe-vibrato-rate = Vibrato-Tempo
pipe-bass-16 = Bass 16′
pipe-bass-8 = Bass 8′
pipe-bass-level = Bass-Pegel
pipe-drive = Drive
pipe-rotor-speed = Rotor
pipe-card-speed = Geschwindigkeit
pipe-rotor-acceleration = Beschleunigung
pipe-rotor-balance = Horn/Trommel
pipe-rotor-mics = Mikrofone
pipe-rotor-off = Rotor aus
pipe-register = Register
pipe-works = Werk
pipe-works-generator = Generator
pipe-works-amplifier = Verstärker
pipe-works-tremulant = Tremulant
pipe-works-noise = Geräusch
pipe-works-lower-reeds = Untere Zungen
pipe-tonewheel = Tonrad
pipe-transistor = Transistor
pipe-off = Aus
pipe-second = Zweite
pipe-third = Dritte
pipe-scanner-v1 = V1
pipe-scanner-v2 = V2
pipe-scanner-v3 = V3
pipe-scanner-c1 = C1
pipe-scanner-c2 = C2
pipe-scanner-c3 = C3
pipe-stop = Stopp
pipe-slow = Langsam
pipe-fast = Schnell
pipe-card-volume = Pegel
pipe-card-expression = Ausdruck
pipe-card-leakage = Leckage
pipe-card-brightness = Hell
pipe-card-vibrato-depth = Vib.-Tiefe
pipe-card-vibrato-rate = Vib.-Hz
pipe-card-bass-level = Bass
pipe-card-rotor-acceleration = Anlauf
pipe-card-rotor-balance = Balance

# Pipe – Pfeifen
pipe-pipes = Pfeifen
pipe-wind = Wind
pipe-voicing = Intonation
pipe-stop-principal-8 = Prinzipal 8′
pipe-stop-octave-4 = Oktave 4′
pipe-stop-fifteenth-2 = Superoktave 2′
pipe-stop-mixture = Mixtur IV
pipe-stop-stopped-8 = Gedackt 8′
pipe-stop-chimney-4 = Rohrflöte 4′
pipe-stop-nazard-2-2-3 = Nasat 2⅔′
pipe-stop-tierce-1-3-5 = Terz 1⅗′
pipe-stop-gamba-8 = Gambe 8′
pipe-stop-trumpet-8 = Trompete 8′
pipe-stop-cromorne-8 = Krummhorn 8′
pipe-stop-subbass-16 = Subbass 16′
pipe-stop-octave-bass-8 = Oktavbass 8′
pipe-stop-trombone-16 = Posaune 16′
pipe-caption-fifteenth = Superoktave
pipe-caption-stopped = Gedackt
pipe-caption-chimney = Rohrflöte
pipe-caption-cromorne = Krummhorn
pipe-caption-subbass = Subbass
pipe-caption-octave-bass = Oktavbass
pipe-caption-trombone = Posaune
pipe-scale = Mensur
pipe-chiff = Ansprache
pipe-noise = Windgeräusch
pipe-wind-pressure = Winddruck
pipe-wind-stability = Windstabilität
pipe-tremulant-depth = Tremulant-Tiefe
pipe-tremulant-rate = Tremulant-Tempo
pipe-swell = Schwellwerk
pipe-temperament = Temperierung
pipe-temperament-key = Grundton
pipe-equal = Gleichstufig
pipe-werckmeister = Werckmeister III
pipe-meantone = Mitteltönig
pipe-kirnberger = Kirnberger III
pipe-vallotti = Vallotti
pipe-distance = Abstand
pipe-case = Gehäuse
pipe-choir = Chor
pipe-nave = Kirchenschiff
pipe-card-wind-stability = Stabilität
pipe-card-tremulant-depth = Trem.-T.
pipe-card-tremulant-rate = Trem.-Hz
pipe-card-pipe-noise = Windger.
pipe-card-wind-pressure = Druck
pipe-card-pipe-chiff = Anspr.
pipe-accordion = Akkordeon
pipe-build-accordion = Bauform Akkordeon
pipe-harmonium = Harmonium
pipe-acc-reeds = Zungen
pipe-acc-register = Register
pipe-acc-bass-register = Bassregister
pipe-acc-musette = Musette
pipe-acc-cassotto = Cassotto
pipe-acc-response = Ansprache
pipe-acc-air = Luft
pipe-acc-key-noise = Klappengeräusch
pipe-acc-breathing = Atmung
pipe-acc-reversal = Balgwechsel
pipe-acc-bellows = Balg
pipe-acc-build = Bauform
pipe-acc-bassoon = Fagott
pipe-acc-clarinet = Klarinette
pipe-acc-piccolo = Piccolo
pipe-acc-oboe = Oboe
pipe-acc-bandoneon = Bandoneon
pipe-acc-violin = Violine
pipe-acc-organ = Orgel
pipe-acc-master = Master
pipe-acc-bass = Bass
pipe-acc-contrabass = Kontrabass
pipe-acc-bright = Hell
pipe-acc-automatic = Automatisch
pipe-acc-card-key-noise = Klappe
pipe-acc-card-response = Anspr.

# Kessel anatomy canvas and its controls.
kessel-canvas-acoustic = Akustisch
kessel-canvas-analog = Analog
kessel-canvas-fm = FM
kessel-canvas-detail = Detail
kessel-canvas-part = Teil laden
kessel-canvas-strike = Anschlagen
kessel-canvas-hit = Schlag
kessel-canvas-closed = Zu
kessel-canvas-open = Offen
kessel-canvas-plate = Becken
kessel-canvas-head = Schlagfell
kessel-canvas-shell = Kessel
kessel-canvas-cavity = Luftpolster
kessel-canvas-trigger = Auslöser
kessel-canvas-resonator = Resonator
kessel-canvas-saturation = Sättigung
kessel-canvas-pitch = Tonhöhe
kessel-canvas-filter = Filter
kessel-canvas-noise = Rauschen
kessel-canvas-vca = VCA
kessel-canvas-envelope = Hüllkurve
kessel-canvas-modulator = Modulator
kessel-canvas-carrier = Träger
kessel-canvas-mixer = Mischer
kessel-canvas-output = Ausgang
kessel-canvas-oscillators = Oszillatoren
kessel-canvas-articulation = Artikulation
kessel-canvas-short-rim = Rand
kessel-canvas-short-crossstick = Rimclick

quartett-model = Modell
quartett-model-choice-0 = Violine
quartett-model-choice-1 = Bratsche
quartett-model-choice-2 = Cello
quartett-model-choice-3 = Kontrabass
quartett-volume = Pegel
quartett-dynamics = Dynamik
quartett-auto-dynamics = Auto-Dynamik
quartett-tuning = Stimmung
quartett-players = Spieler
quartett-players-choice-0 = Solo
quartett-players-choice-1 = Duo
quartett-width = Breite
quartett-articulation = Spielweise
quartett-articulation-choice-0 = Arco
quartett-articulation-choice-1 = Spiccato
quartett-articulation-choice-2 = Tremolo
quartett-articulation-choice-3 = Pizzicato
quartett-articulation-choice-4 = Col legno
quartett-articulation-choice-5 = Flageolett
quartett-articulation-choice-6 = Endlos
quartett-key-switches = Umschalttasten
quartett-string-auto = Saite
quartett-string-auto-choice-0 = Auto
quartett-string-auto-choice-1 = IV
quartett-string-auto-choice-2 = III
quartett-string-auto-choice-3 = II
quartett-string-auto-choice-4 = I
quartett-open-strings = Leersaiten
quartett-open-strings-choice-0 = vermeiden
quartett-open-strings-choice-1 = erlauben
quartett-portamento-threshold = Portamento-Schwelle
quartett-portamento-time = Portamento-Zeit
quartett-bend-range = Bend-Bereich
quartett-vibrato = Vibrato
quartett-vibrato-rate = Vibrato-Tempo
quartett-vibrato-onset = Vibrato-Einsatz
quartett-tremolo-rate = Tremolo-Tempo
quartett-tremolo-sync = Tremolo-Sync
quartett-tremolo-sync-choice-0 = frei
quartett-tremolo-sync-choice-1 = 1/16
quartett-tremolo-sync-choice-2 = 1/32
quartett-spiccato-length = Spiccato-Länge
quartett-release = Ausklang
quartett-release-choice-0 = kurz
quartett-release-choice-1 = natürlich
quartett-release-choice-2 = lang
quartett-pressure = Druck
quartett-contact-point = Kontaktstelle
quartett-bow-noise = Bogengeräusch
quartett-attack = Ansatz
quartett-strings = Saiten
quartett-strings-choice-0 = Darm
quartett-strings-choice-1 = Synthetik
quartett-strings-choice-2 = Stahl
quartett-pluck-position = Zupfposition
quartett-snap = Schnarren
quartett-mute = Dämpfer
quartett-resonance = Resonanz
quartett-wolf = Wolfton
quartett-body = Klangneigung
quartett-perspective = Perspektive
quartett-perspective-choice-0 = Nah
quartett-perspective-choice-1 = Raum
quartett-perspective-choice-2 = Saal
quartett-play = Spiel
quartett-bow = Bogen
quartett-instrument = Instrument
quartett-corpus = Korpus
quartett-card-portamento-time = Portzeit
quartett-card-vibrato-rate = Vib.-Hz
quartett-card-vibrato-onset = Einsatz
quartett-card-tremolo-rate = Tremolo
quartett-card-spiccato-length = Spiccato
quartett-card-contact-point = Kontakt
quartett-card-bow-noise = Reibung
quartett-card-bend-range = Bend
quartett-card-pluck-position = Zupfpos.
quartett-card-body = Farbe
quartett-card-key-switches = Schalttasten

## Quartett · device canvas
quartett-view-control = Steuerung
quartett-view-frog = Frosch
quartett-view-tip = Spitze
quartett-view-down = Abstrich
quartett-view-up = Aufstrich
quartett-view-length = Mensur { $mm } mm · Bogen { $cm } cm
quartett-view-hand = Lage { $number }
quartett-view-string = Saite { $name }, { $position }. Lage
quartett-view-finger = Finger { $number }
quartett-view-harmonic = Flageolettknoten
quartett-view-open = Leersaite
quartett-view-status = Spielweise { $name }
quartett-view-bridge = Steg
quartett-view-board = Griffbr.
quartett-view-helmholtz = Helmholtz
quartett-view-surface = Oberfläche
quartett-view-crunch = Knirschen
quartett-view-modes = Korpusmoden
quartett-view-hill = Steghügel
quartett-view-wolf-note = Wolf { $note }
quartett-view-strings-part = Saiten
quartett-view-card-art = Spielart
quartett-view-card-auto = Auto-Dyn.
quartett-view-card-perspective = Perspekt.
quartett-view-card-threshold = Schwelle
quartett-view-response = Korpusfrequenzgang von 40 Hz bis 8 kHz
quartett-view-peak = { $mode } bei { $frequency } Hz
quartett-view-partials = Teiltöne der Saite { $name }, Grundton { $frequency } Hz

# Wind
wind-player = Spieler
wind-instrument = Instrument
wind-space = Raum
wind-jazz = Jazz
wind-close = Nah
wind-hall = Saal
wind-voices = Stimmen
wind-voices-choice-0 = Mono
wind-voices-choice-1 = Poly
wind-polyphony = Polyphonie
wind-spread = Streuung
wind-volume = Pegel
wind-tuning = Stimmung
wind-source = Atemquelle
wind-source-choice-0 = Auto
wind-source-choice-1 = MIDI
wind-source-choice-2 = Regler
wind-controller = Atem-Controller
wind-controller-choice-0 = CC 2
wind-controller-choice-1 = CC 11
wind-controller-choice-2 = CC 1
wind-controller-choice-3 = Kanal
wind-controller-choice-4 = Taste
wind-breath = Atem
wind-midi-expression = Ausdruck
wind-midi-modulation = Modulation
wind-curve = Atemkurve
wind-dynamics = Dynamik
wind-swell = Schwellen
wind-breathing = Atmung
wind-tongue = Zunge
wind-legato = Legato
wind-legato-choice-0 = Bindung
wind-legato-choice-1 = Immer
wind-legato-choice-2 = Aus
wind-glide = Portamento
wind-glide-mode = Portamento-Modus
wind-glide-mode-choice-0 = Aus
wind-glide-mode-choice-1 = Legato
wind-glide-mode-choice-2 = Immer
wind-priority = Notenpriorität
wind-priority-choice-0 = Letzte
wind-priority-choice-1 = Höchste
wind-priority-choice-2 = Tiefste
wind-bend = Biegebereich
wind-vib-type = Vibrato-Art
wind-vib-type-choice-0 = Atem
wind-vib-type-choice-1 = Kiefer
wind-vib-type-choice-2 = Lippen
wind-vibrato = Vibrato-Tiefe
wind-rate = Vibrato-Tempo
wind-delay = Verzögerung
wind-wheel = Vibrato-Quelle
wind-wheel-choice-0 = Auto
wind-wheel-choice-1 = Modrad
wind-noise = Atemgeräusch
wind-growl = Growl
wind-flutter = Flatterzunge
wind-intonation = Intonation
wind-distance = Abstand
wind-axis = Achse
wind-room = Raum
wind-width = Breite
wind-ww-exciter = Anregung
wind-ww-exciter-choice-0 = Einfach
wind-ww-exciter-choice-1 = Doppelt
# Wind instrument panel, air jet (design B).
wind-ww-exciter-choice-2 = Anblasen
# Wind instrument panel, air jet (design B).
wind-jet-length = Anblaslänge
# Wind instrument panel, air jet (design B).
wind-jet-offset = Anblaswinkel
# Wind instrument panel, air jet (design B).
wind-coverage = Abdeckung
# Wind instrument panel, air jet (design B).
wind-air = Luft
wind-ww-size = Größe
wind-ww-taper = Konizität
wind-ww-width = Weite
wind-ww-colour = Klangfarbe
wind-ww-reed = Blatt
wind-ww-opening = Öffnung
wind-ww-lip = Lippendruck
wind-ww-damping = Dämpfung
wind-card-polyphony = Limit
wind-card-curve = Kurve
wind-card-bend = Bend
wind-card-delay = Einsatz
wind-card-noise = Rauschen
wind-card-flutter = Flattern
wind-card-intonation = Drift
wind-card-glide-mode = Gleitmodus
wind-card-controller = Controller
wind-card-vib-type = Art
wind-card-wheel = Vib.-Quelle
wind-card-ww-damping = Dämpf.
wind-card-vibrato = Vibrato
wind-card-rate = Tempo
wind-card-ww-lip = Lippen
wind-card-priority = Priorität
wind-card-glide = Gleiten
# Wind instrument panel, air jet (design B).
wind-card-jet-length = Länge
# Wind instrument panel, air jet (design B).
wind-card-jet-offset = Winkel
# Wind instrument panel, air jet (design B).
wind-card-ww-exciter = Anregung
# Wind instrument panel, brass controls (design B).
wind-model = Modell
# Wind instrument panel, brass controls (design B).
wind-model-choice-0 = Holz
# Wind instrument panel, brass controls (design B).
wind-model-choice-1 = Blech
# Wind instrument panel, brass controls (design B).
wind-br-size = Größe
# Wind instrument panel, brass controls (design B).
wind-profile = Mensur
# Wind instrument panel, brass controls (design B).
wind-bell = Trichter
# Wind instrument panel, brass controls (design B).
wind-cup = Mundstück
# Wind instrument panel, brass controls (design B).
wind-valves = Mechanik
# Wind instrument panel, brass controls (design B).
wind-valves-choice-0 = 3 Ventile
# Wind instrument panel, brass controls (design B).
wind-valves-choice-1 = 4 Ventile
# Wind instrument panel, brass controls (design B).
wind-valves-choice-2 = Zug
# Wind instrument panel, brass controls (design B).
wind-lips = Lippen
# Wind instrument panel, brass controls (design B).
wind-tension = Spannung
# Wind instrument panel, brass controls (design B).
wind-brassiness = Schmettern
# Wind instrument panel, brass controls (design B).
wind-mute = Dämpfer
# Wind instrument panel, brass controls (design B).
wind-mute-choice-0 = Aus
# Wind instrument panel, brass controls (design B).
wind-mute-choice-1 = Straight
# Wind instrument panel, brass controls (design B).
wind-mute-choice-2 = Cup
# Wind instrument panel, brass controls (design B).
wind-mute-choice-3 = Harmon
# Wind instrument panel, brass controls (design B).
wind-mute-choice-4 = Plunger
# Wind instrument panel, brass controls (design B).
wind-opening = Öffnung
# Wind instrument panel, brass controls (design B).
wind-stop = Stopfen
# Wind instrument panel, brass controls (design B).
wind-valve-time = Ventilzeit
# Wind instrument panel, brass controls (design B).
wind-slide-mode = Zug-Legato
# Wind instrument panel, brass controls (design B).
wind-slide-mode-choice-0 = Gleiten
# Wind instrument panel, brass controls (design B).
wind-slide-mode-choice-1 = Zunge
# Wind, design B, canvas and part menus.
wind-view-exciter = Erreger
# Wind, design B, canvas and part menus.
wind-view-bore = Bohrung
# Wind, design B, canvas and part menus.
wind-view-valves = Ventile
# Wind, design B, canvas and part menus.
wind-view-range = Umfang
# Wind, design B, canvas and part menus.
wind-view-register = Register
# Wind, design B, canvas and part menus.
wind-view-harmonic = Naturton
# Wind, design B, canvas and part menus.
wind-view-threshold = Schwelle
# Wind, design B, canvas and part menus.
wind-view-auto = Automatisch
# Wind, design B, canvas and part menus.
wind-view-parameter = Parameter
# Wind, design B, canvas and part menus.
wind-view-holes = Tonlöcher
# Wind, design B, canvas and part menus.
wind-view-clarinet = Klarinette
# Wind, design B, canvas and part menus.
wind-view-soprano = Sopransaxofon
# Wind, design B, canvas and part menus.
wind-view-alto = Altsaxofon
# Wind, design B, canvas and part menus.
wind-view-tenor = Tenorsaxofon
# Wind, design B, canvas and part menus.
wind-view-baritone = Baritonsaxofon
# Wind, design B, canvas and part menus.
wind-view-oboe = Oboe
# Wind, design B, canvas and part menus.
wind-view-bassoon = Fagott
# Wind, design B, canvas and part menus.
wind-view-hybrid = Rohrblatt-Hybrid
# Wind, design B, canvas and part menus.
wind-view-trumpet = Trompete
# Wind, design B, canvas and part menus.
wind-view-flugel = Flügelhorn
# Wind, design B, canvas and part menus.
wind-view-trombone = Posaune
# Wind, design B, canvas and part menus.
wind-view-horn = Horn
# Wind, design B, canvas and part menus.
wind-view-tuba = Tuba
# Wind, design B, canvas and part menus.
wind-view-flute = Querflöte
# Wind, design B, canvas and part menus.
wind-view-bass-flute = Bassflöte

# Pick, acoustic guitar controls (#614).
pick-playing = Spiel
# Pick, acoustic guitar controls (#614).
pick-strings = Saiten
# Pick, acoustic guitar controls (#614).
pick-body = Korpus
# Pick, acoustic guitar controls (#614).
pick-volume = Lautstärke
# Pick, acoustic guitar controls (#614).
pick-tuning = Stimmung
# Pick, acoustic guitar controls (#614).
pick-articulation = Spielweise
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-0 = Normal
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-1 = Abgedämpft
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-2 = Flageolett
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-3 = Dead note
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-4 = Slide
# Pick, acoustic guitar controls (#614).
pick-pluck = Anschlag
# Pick, acoustic guitar controls (#614).
pick-pluck-choice-0 = Finger
# Pick, acoustic guitar controls (#614).
pick-pluck-choice-1 = Nagel
# Pick, acoustic guitar controls (#614).
pick-pluck-choice-2 = Plektrum
# Pick, acoustic guitar controls (#614).
pick-hardness = Härte
# Pick, acoustic guitar controls (#614).
pick-point = Anschlagpunkt
# Pick, acoustic guitar controls (#614).
pick-variation = Variation
# Pick, acoustic guitar controls (#614).
pick-noises = Geräusche
# Pick, acoustic guitar controls (#614).
pick-bend-range = Bend-Bereich
# Pick, acoustic guitar controls (#614).
pick-vibrato-rate = Vibrato-Tempo
# Pick, acoustic guitar controls (#614).
pick-let-ring = Ausklingen
# Pick, acoustic guitar controls (#614).
pick-string-tuning = Saitenstimmung
# Pick, acoustic guitar controls (#614).
pick-string-tuning-choice-0 = Standard
# Pick, acoustic guitar controls (#614).
pick-string-tuning-choice-1 = Drop D
# Pick, acoustic guitar controls (#614).
pick-string-tuning-choice-2 = DADGAD
# Pick, acoustic guitar controls (#614).
pick-string-tuning-choice-3 = Open G
# Pick, acoustic guitar controls (#614).
pick-string-tuning-choice-4 = Open D
# Pick, acoustic guitar controls (#614).
pick-string-tuning-choice-5 = Halbton tiefer
# Pick, acoustic guitar controls (#614).
pick-capo = Kapodaster
# Pick, acoustic guitar controls (#614).
pick-position = Lage
# Pick, acoustic guitar controls (#614).
pick-open-strings = Leersaiten
# Pick, acoustic guitar controls (#614).
pick-strum = Schlag
# Pick, acoustic guitar controls (#614).
pick-window = Fenster
# Pick, acoustic guitar controls (#614).
pick-strum-time = Schlagzeit
# Pick, acoustic guitar controls (#614).
pick-direction = Richtung
# Pick, acoustic guitar controls (#614).
pick-direction-choice-0 = Auto
# Pick, acoustic guitar controls (#614).
pick-direction-choice-1 = Abwärts
# Pick, acoustic guitar controls (#614).
pick-direction-choice-2 = Aufwärts
# Pick, acoustic guitar controls (#614).
pick-grid = Raster
# Pick, acoustic guitar controls (#614).
pick-grid-choice-0 = Achtel
# Pick, acoustic guitar controls (#614).
pick-grid-choice-1 = Sechzehntel
# Pick, acoustic guitar controls (#614).
pick-muted = Gedämpfte Saiten
# Pick, acoustic guitar controls (#614).
pick-legato = Legato
# Pick, acoustic guitar controls (#614).
pick-legato-choice-0 = Aus
# Pick, acoustic guitar controls (#614).
pick-legato-choice-1 = Hammer-on
# Pick, acoustic guitar controls (#614).
pick-legato-choice-2 = Slide
# Pick, acoustic guitar controls (#614).
pick-slide-time = Slide-Zeit
# Pick, acoustic guitar controls (#614).
pick-mute = Dämpfung
# Pick, acoustic guitar controls (#614).
pick-build = Bauform
# Pick, acoustic guitar controls (#614).
pick-build-choice-0 = Konzert
# Pick, acoustic guitar controls (#614).
pick-build-choice-1 = Western
# Pick, acoustic guitar controls (#614).
pick-build-choice-2 = Zwölfsaitig
# Pick, acoustic guitar controls (#614).
pick-age = Saitenalter
# Pick, acoustic guitar controls (#614).
pick-resonance = Resonanz
# Pick, acoustic guitar controls (#614).
pick-buzz = Schnarren
# Pick, acoustic guitar controls (#614).
pick-mic = Mikrofon
# Pick, acoustic guitar controls (#614).
pick-mic-choice-0 = Schallloch
# Pick, acoustic guitar controls (#614).
pick-mic-choice-1 = Griffbrett
# Pick, acoustic guitar controls (#614).
pick-mic-choice-2 = Steg-Piezo
# Pick, acoustic guitar controls (#614).
pick-distance = Abstand
# Pick, acoustic guitar controls (#614).
pick-card-point = Ort (mm)
# Pick, acoustic guitar controls (#614).
pick-card-vibrato-rate = Vibrato
# Pick, acoustic guitar controls (#614).
pick-card-bend-range = Bend
# Pick, acoustic guitar controls (#614).
pick-card-noises = Geräusch
# Pick, acoustic guitar controls (#614).
pick-card-capo = Kapo
# Pick, acoustic guitar controls (#614).
pick-card-age = Alter
# Pick, acoustic guitar controls (#614).
pick-card-mute = Dämpf.
# Pick, acoustic guitar controls (#614).
pick-card-slide-time = Slide

pick-model = Modell
pick-model-choice-0 = Akustik
pick-model-choice-1 = E-Gitarre
pick-model-choice-2 = Bass
pick-pickup-select = Tonabnehmer
pick-pickup-select-choice-0 = Hals
pick-pickup-select-choice-1 = Hals + Mitte
pick-pickup-select-choice-2 = Mitte
pick-pickup-select-choice-3 = Mitte + Steg
pick-pickup-select-choice-4 = Steg
pick-pickup-type = Typ
pick-pickup-type-choice-0 = Single Coil
pick-pickup-type-choice-1 = Humbucker
pick-tone = Ton
pick-bass-pickup = Bass-Pickup
pick-bass-pickup-choice-0 = Hals
pick-bass-pickup-choice-1 = Beide
pick-bass-pickup-choice-2 = Steg
pick-winding = Saitentyp
pick-winding-choice-0 = Roundwound
pick-winding-choice-1 = Flatwound
pick-bass-build = Basssaiten
pick-bass-build-choice-0 = Viersaitig
pick-bass-build-choice-1 = Fünfsaitig
pick-amp = Verstärker
pick-amp-choice-0 = Clean
pick-amp-choice-1 = Crunch
pick-amp-choice-2 = Lead
pick-gain = Gain
pick-bass = Bässe
pick-mid = Mitten
pick-treble = Höhen
pick-cabinet = Box
pick-cabinet-choice-0 = 1 × 12
pick-cabinet-choice-1 = 2 × 12
pick-cabinet-choice-2 = 4 × 12
pick-mic-axis = Achse
pick-output = Ausgang
pick-output-choice-0 = DI
pick-output-choice-1 = Amp
pick-output-choice-2 = Mix
pick-drive = Drive
pick-amp-off = Amp aus
pick-profile = Plektrum
pick-profile-choice-0 = Basis
pick-profile-choice-1 = Mild
pick-profile-choice-2 = Weich
# Pick, design B, instrument page (#616).
pick-view-guitar = Gitarre
# Pick, design B, instrument page (#616).
pick-view-instrument = Instrument
# Pick, design B, instrument page (#616).
pick-view-string = Saite
# Pick, design B, instrument page (#616).
pick-view-fret = Bund
# Pick, design B, instrument page (#616).
pick-view-capo = Kapo
# Pick, design B, instrument page (#616).
pick-view-open = Leer
# Pick, design B, instrument page (#616).
pick-view-style = Technik
# Pick, design B, instrument page (#616).
pick-view-enabled = Kapo aktiv
# Pick, design B, instrument page (#616).
pick-view-pickup = Pickup
# Pick, design B, instrument page (#616).
pick-view-play = Spiel
