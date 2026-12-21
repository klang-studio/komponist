## Value texts (`komponist_model::params::ValueTexts`): switch states and the percent suffix.

# A switch that is on.
value-on = On

# A switch that is off, and the lowest value of a time that means off.
value-off = Off

# Suffix of a percent value (German with a space, English without).
value-percent = %

# hexa algorithm 0: free routing.
value-free = Free

# Sampler end point at its maximum: plays to the end of the sample.
value-end = End

# volt glide and fade at their lowest value (lower case in the German UI).
value-off-lower = off

# pixel: a loop or release step that is not set (lower case like value-off-lower).
value-none = none

# volt octave offsets: the unit after the number.
value-unit-octave = oct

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
param-volume = Volume

# Stereo width.
param-width = Width

# Filter cutoff.
param-cutoff = Cutoff

# Filter resonance.
param-resonance = Resonance

# Frequency ratio (hexa) or compressor ratio.
param-ratio = Ratio

# Lookahead switch.
param-lookahead = Lookahead

# Rate of an LFO or the arpeggiator.
param-rate = Rate

# Gate length of the arpeggiator.
param-gate = Gate

# A mode choice.
param-mode = Mode

# A type choice.
param-type = Type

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
param-time = Time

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
param-hexa-algorithm = Algorithm

# hexa: master balance.
param-hexa-balance = Balance

# hexa: the level of an operator; the number is appended („Op 1“).
param-hexa-op-level = Op

# hexa: whether the operator is heard (a carrier); the number is appended.
param-hexa-op-output = Carrier

# hexa: which value sets an operator's pitch (ratio, semitones, Hz); the number is appended.
param-hexa-pitch-mode = Pitch Mode

# hexa: an operator's transposition in semitones; the number is appended.
param-hexa-semitones = Semi

# hexa: an operator's fixed frequency; the number is appended.
param-hexa-frequency = Freq

# hexa: an operator's waveform; the number is appended.
param-hexa-wave = Wave

# hexa: how an operator modulates others; the number is appended.
param-hexa-fm-mode = FM Mode

# hexa: the resonance of a filter operator, short for its one-column knob; the number is appended.
param-hexa-resonance = Reso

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
param-hexa-attack-curve = Curve A

# hexa: envelope decay curve.
param-hexa-decay-curve = Curve D

# hexa: envelope release curve.
param-hexa-release-curve = Curve R

# hexa: LFO waveform.
param-hexa-shape = Shape

# hexa: LFO start phase.
param-hexa-phase = Phase

# hexa: LFO output level, also as a modulation target.
param-hexa-amount = Amount

# hexa: the source of a modulation route.
param-hexa-source = Source

# hexa: the second source scaling a route's depth.
param-hexa-via = Via

# hexa: the target of a modulation route.
param-hexa-target = Target

# hexa: the depth of a modulation route.
param-hexa-depth = Depth

# hexa: filter slope.
param-hexa-slope = Slope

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
param-hexa-damping = Damping

# hexa: an effect's position in the chain.
param-hexa-position = Position

# hexa: output level after all effects.
param-hexa-fx-level = FX Level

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
param-hexa-pitch = Pitch

# hexa: the depth towards operator `$n` as a modulation target.
param-hexa-depth-to = Depth → Op { $n }

# hexa: operator `$n` as a group of modulation targets.
label-hexa-op = Op { $n }

# hexa: LFO `$n`, as a modulation source and as a group of targets.
label-hexa-lfo = LFO { $n }

# hexa: modulation envelope `$n`, as a source and as a group of targets.
label-hexa-env = Envelope { $n }

# hexa: the voice filter as a group of modulation targets.
label-hexa-filter = Filter

# hexa: the global modulation targets (volume, tune, balance, glide) as a group.
label-hexa-global = Global

# hexa: an operator's envelope stages as a group of modulation targets.
label-hexa-op-envelope = Envelope

# hexa: LFOs `$first` to `$last` as a group of modulation sources and targets.
label-hexa-lfo-range = LFO { $first }–{ $last }

# hexa: modulation envelopes `$first` to `$last` as a group of sources and targets.
label-hexa-env-range = Envelope { $first }–{ $last }

# hexa: the title of the modulation matrix.
label-hexa-modulation = Modulation

# hexa: modulation route `$n`, a row of the matrix.
label-hexa-route = Route { $n }

# hexa: what a screen reader says about a route after its name: source, via (the part in
# brackets is left out without one), target and depth („Velocity → Op 2 · Level, +45 %“).
label-hexa-route-text = { $source }[ via { $via }] → { $target }, { $depth }

# hexa (#460): the title of the FM routing grid with the algorithm its routing matches, a number or „Frei“.
label-hexa-routing = FM routing · Algorithm { $algorithm }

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
label-hexa-routing-output = { $op } audible

# hexa: accessible description of the voice filter's curve.
label-hexa-filter-description = Frequency response of the filter with cutoff and resonance over the spectrum of the filtered sound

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
label-hexa-reverb = Reverb

# hexa: a modulation target `$name` in group `$group` („Op 2 · Level“).
choice-hexa-target = { $group } · { $name }

# hexa: no modulation source or target (an empty route).
choice-hexa-none = —

# hexa: the entry of a source or target menu that empties the route.
choice-hexa-none-menu = — (none)

# hexa modulation source.
choice-hexa-velocity = Velocity

# hexa modulation source: the played key.
choice-hexa-key-track = Keytrack

# hexa modulation source.
choice-hexa-aftertouch = Aftertouch

# hexa modulation source.
choice-hexa-mod-wheel = Mod Wheel

# hexa modulation source.
choice-hexa-pitch-bend = Pitch Bend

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
choice-hexa-pitch-semitone = Semi

# hexa pitch mode: a fixed frequency.
choice-hexa-pitch-frequency = Hz

# hexa operator and LFO waveform.
choice-hexa-wave-sine = Sine

# hexa operator and LFO waveform.
choice-hexa-wave-triangle = Triangle

# hexa operator waveform.
choice-hexa-wave-saw = Saw

# hexa operator and LFO waveform.
choice-hexa-wave-square = Square

# hexa operator waveform: the positive half of a sine.
choice-hexa-wave-half = Half Sine

# hexa operator waveform.
choice-hexa-wave-noise = Noise

# hexa LFO waveform.
choice-hexa-lfo-saw-up = Saw Up

# hexa LFO waveform.
choice-hexa-lfo-saw-down = Saw Down

# hexa LFO waveform: a new random value every period.
choice-hexa-lfo-sample-hold = S&H

# hexa LFO waveform: random values without steps.
choice-hexa-lfo-smooth-random = Smooth Random

# hexa operator type.
choice-hexa-type-oscillator = Oscillator

# hexa operator and filter type.
choice-hexa-low-pass = Low Pass

# hexa operator and filter type.
choice-hexa-high-pass = High Pass

# hexa operator and filter type.
choice-hexa-band-pass = Band Pass

# hexa filter type.
choice-hexa-notch = Notch

# hexa FM mode: phase modulation.
choice-hexa-fm-phase = Phase

# hexa FM mode: linear frequency modulation.
choice-hexa-fm-linear = Linear

# hexa FM mode.
choice-hexa-fm-pulse-width = Pulse Width

# hexa FM mode: hard sync.
choice-hexa-fm-sync = Sync

# hexa FM mode: ring modulation.
choice-hexa-fm-ring = Ring

# hexa distortion type.
choice-hexa-dist-soft = Soft

# hexa distortion type.
choice-hexa-dist-hard = Hard

# hexa distortion type: a wavefolder.
choice-hexa-dist-fold = Fold

# hexa delay mode: echoes on both sides.
choice-hexa-delay-stereo = Stereo

# hexa: an effect's position in the chain („Pos. 3“).
value-hexa-position = Pos. { $n }

# hexa card, page 1.
page-hexa-operators = Operators

# hexa card, page 2.
page-hexa-sound = Sound

# hexa card, page 3.
page-hexa-envelopes = Envelopes

# hexa card, page 4: the page with the modulation matrix.
page-hexa-matrix = Matrix

# hexa card, page 5: the page with the master effects.
page-hexa-effects = Effects

# Title of hexa's envelope graph while it shows the envelope of operator `$op`.
graph-title-hexa-amp = Op { $op } · Amplitude

# Title of hexa's envelope graph while it shows modulation envelope `$n`.
graph-title-hexa-mod-env = Mod { $n } · Envelope

# Accessible description of hexa's envelope graph.
graph-description-hexa-envelope = Envelope of the selected operator or modulation envelope.

# Accessible description of hexa's LFO graph.
graph-description-hexa-lfo = Shape of the selected LFO with its delay and fade.

# hexa card: the dropdown choosing the envelope the envelope page shows.
label-hexa-envelope-view = Envelope

# hexa card: the dropdown choosing the LFO the envelope page shows.
label-hexa-lfo-view = LFO

# hexa card: heading of the operator envelopes in the envelope dropdown.
label-hexa-heading-operators = Operators

# hexa card: heading of the modulation envelopes in the envelope dropdown.
label-hexa-heading-modulation = Modulation

# hexa card: modulation envelope `$n` in the envelope dropdown („Mod 3“).
label-hexa-mod-env = Mod { $n }

# hexa card: the label of LFO parameter `$name` under its knob on the envelope page, where the
# dropdown names the LFO („LFO-Delay“).
label-hexa-lfo-control = LFO { $name }

# hexa card: the label of the LFO amount under its knob on the envelope page (shorter in English
# than `label-hexa-lfo-control` with the amount, which does not fit).
label-hexa-lfo-amount = LFO Depth

## EQ (`internal/eq.rs`).

# EQ output gain.
param-eq-out = Output

# EQ: band switch; `$n` is the band number.
param-eq-band-on = Band { $n } On

# EQ: filter type of a band; `$n` is the band number.
param-eq-band-type = Type { $n }

# EQ: frequency of a band; `$n` is the band number.
param-eq-band-freq = Freq { $n }

# EQ: gain of a band; `$n` is the band number.
param-eq-band-gain = Gain { $n }

# EQ: Q of a band; `$n` is the band number.
param-eq-band-q = Q { $n }

# EQ and hexa's voice filter: live spectrum switch.
param-analyse = Analysis

# EQ band type: low cut.
choice-eq-type-low-cut = Low cut

# EQ band type, short for the narrow switch of the card: low cut.
choice-eq-type-low-cut-short = LC

# EQ band type: low shelf.
choice-eq-type-low-shelf = Low shelf

# EQ band type, short for the narrow switch of the card: low shelf.
choice-eq-type-low-shelf-short = LS

# EQ band type: bell (German „Glocke“).
choice-eq-type-bell = Bell

# EQ band type, short for the narrow switch of the card: bell.
choice-eq-type-bell-short = Bell

# EQ band type: high shelf.
choice-eq-type-high-shelf = High shelf

# EQ band type, short for the narrow switch of the card: high shelf.
choice-eq-type-high-shelf-short = HS

# EQ band type: high cut.
choice-eq-type-high-cut = High cut

# EQ band type, short for the narrow switch of the card: high cut.
choice-eq-type-high-cut-short = HC

## Delay (`internal/delay.rs`). The note values (1/8, 1/4T …) are notation and stay in code.

# Delay: ping-pong switch.
param-delay-ping-pong = Ping-Pong

# Delay: note value of the tempo sync.
param-delay-note = Note Value

## Hall / Reverb (`internal/hall.rs`).

# Reverb: room size in metres.
param-hall-size = Size

# Reverb: damping frequency.
param-hall-damping = Damping

# Reverb: modulation depth (short, a knob label).
param-hall-modulation = Mod.

# Reverb: the room character.
param-hall-room = Space

# Reverb: freeze switch.
param-hall-freeze = Freeze

# Reverb: wet signal only.
param-hall-wet-only = Wet Only

# Reverb room: smallest.
choice-hall-room-chamber = Room

# Reverb room: medium.
choice-hall-room-hall = Hall

# Reverb room: largest.
choice-hall-room-church = Church

## Limiter (`internal/limiter.rs`).

# Limiter: input gain.
param-limiter-gain = Input

## presse (`internal/presse.rs`).

# Compressor: knee width.
param-presse-knee = Knee

# Compressor: level detector.
param-presse-detector = Detector

# Compressor: sidechain high-pass.
param-presse-sc-hpf = SC HP

# Compressor: listen to the sidechain.
param-presse-sc-listen = SC Listen

# Compressor: auto release (short).
param-presse-auto-release = Auto Rel.

# Compressor: auto makeup (short).
param-presse-auto-makeup = Auto Mkp.

## Arpeggiator (`internal/arpeggiator.rs`). The rates (1/8, 1/16T …) are notation and stay in code.

# Arpeggiator: pattern mode.
param-arp-pattern = Pattern

# Arpeggiator: octave count.
param-arp-octaves = Octaves

# Arpeggiator: latch the held keys.
param-arp-hold = Hold

# Arpeggiator pattern: upwards.
choice-arp-up = Up

# Arpeggiator pattern: downwards.
choice-arp-down = Down

# Arpeggiator pattern: up and down.
choice-arp-up-down = Up/Down

# Arpeggiator pattern: random order.
choice-arp-random = Random

# Arpeggiator pattern: in the order the keys went down.
choice-arp-as-played = As Played

## Tonleiter / Scale (`internal/tonleiter.rs`). Note names C D E F G A B are the same in every language.

# Scale: the root note.
param-scale-root = Root

# Scale: the scale type.
param-scale-scale = Scale

# Scale type.
choice-scale-major = Major

# Scale type.
choice-scale-minor = Minor

# Scale type.
choice-scale-harmonic-minor = Harmonic Minor

# Scale type.
choice-scale-melodic-minor = Melodic Minor

# Scale type.
choice-scale-dorian = Dorian

# Scale type.
choice-scale-phrygian = Phrygian

# Scale type.
choice-scale-lydian = Lydian

# Scale type.
choice-scale-mixolydian = Mixolydian

# Scale type.
choice-scale-locrian = Locrian

# Scale type.
choice-scale-pentatonic-major = Pentatonic Major

# Scale type.
choice-scale-pentatonic-minor = Pentatonic Minor

# Scale type.
choice-scale-blues = Blues

# Scale type.
choice-scale-whole-tone = Whole Tone

# Scale type.
choice-scale-chromatic = Chromatic

# Scale: a key outside the scale becomes the nearest allowed one.
choice-scale-mode-nearest = Nearest

# Scale: a key outside the scale moves up.
choice-scale-mode-up = Up

# Scale: a key outside the scale moves down.
choice-scale-mode-down = Down

# Scale: a key outside the scale is dropped.
choice-scale-mode-filter = Filter

## Sampler (`sampler/mod.rs`); the number of the pad is appended where the name says `$pad`.

# Sampler: tuning of the whole kit.
param-sampler-kit-tune = Kit Tune

# Sampler: the selected pad follows the MIDI input.
param-sampler-follow = Pad follows input

# Sampler: sample start of pad `$pad`.
param-sampler-start = Start { $pad }

# Sampler: sample end of pad `$pad`.
param-sampler-end = End { $pad }

# Sampler: playback mode of pad `$pad`.
param-sampler-mode = Mode { $pad }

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
param-sampler-level = Level { $pad }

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
param-volt-osc-a = Osc A

# volt: waveform of oscillator B.
param-volt-osc-b = Osc B

# volt: pulse width of oscillator A.
param-volt-width-a = Width A

# volt: pulse width of oscillator B.
param-volt-width-b = Width B

# volt: octave of oscillator B.
param-volt-b-oct = B Oct.

# volt: fine tune of oscillator B.
param-volt-b-fine = B Fine

# volt: balance of oscillator A and B.
param-volt-osc-mix = Mix A/B

# volt: noise level.
param-volt-noise = Noise

# volt: high-pass frequency.
param-volt-hp = HP

# volt: how far the filter envelope moves the cutoff.
param-volt-env-amount = Env Amt.

# volt: LFO waveform.
param-volt-lfo-shape = Shape

# volt: LFO divider when synced to the tempo.
param-volt-lfo-div = Divider

# volt matrix: source of slot `$n`.
param-volt-source = Source { $n }

# volt matrix: destination of slot `$n`.
param-volt-target = Target { $n }

# volt matrix: amount of slot `$n`.
param-volt-amount = Amount { $n }

# volt: velocity to filter envelope amount.
param-volt-vel-filter = Vel → Env

# volt: mod wheel to vibrato.
param-volt-wheel-vib = Wheel → Vib.

# volt: channel pressure to cutoff.
param-volt-at-cut = Press → Cut

# volt: glide only between legato notes.
param-volt-glide-legato = Glide Legato

# volt: number of voices.
param-volt-voices = Voices

# volt: octave shift.
param-volt-octave = Oct.

# volt: envelope attack (one letter).
param-volt-envelope-a = A

# volt: envelope decay (one letter).
param-volt-envelope-d = D

# volt: envelope sustain (one letter).
param-volt-envelope-s = S

# volt: envelope release (one letter).
param-volt-envelope-r = R

# Waveform.
choice-volt-wave-sine = Sine

# Waveform.
choice-volt-wave-triangle = Triangle

# Waveform.
choice-volt-wave-saw = Saw

# Waveform.
choice-volt-wave-square = Square

# LFO shape: sample and hold.
choice-volt-lfo-random = Random

# LFO shape: smoothed random.
choice-volt-lfo-smooth = Smooth

# LFO divider.
choice-volt-div-4-bars = 4 Bars

# LFO divider.
choice-volt-div-2-bars = 2 Bars

# LFO divider.
choice-volt-div-1-bar = 1 Bar

# volt matrix source: the third envelope.
choice-volt-source-env3 = Env 3

# volt matrix source: mod wheel.
choice-volt-source-wheel = Mod Wheel

# volt matrix source: channel pressure.
choice-volt-source-pressure = Pressure

# volt matrix destination.
choice-volt-dest-pitch = Pitch

# volt matrix destination.
choice-volt-dest-pitch-b = Osc B Pitch

# volt matrix destination.
choice-volt-dest-lfo1-rate = LFO 1 Rate

# volt matrix destination.
choice-volt-dest-lfo2-rate = LFO 2 Rate

# volt card, page 1.
page-volt-sound = Sound

# volt card, page 2.
page-volt-envelopes = Envelopes

# volt card, page 3.
page-volt-matrix = Matrix

# Name above the envelope switch on volt's page 2.
label-volt-envelope = Envelope

# Name above the LFO switch on volt's page 2.
label-volt-lfo = LFO

# Title of volt's envelope graph; `$name` is the name of the chosen envelope.
graph-title-volt-envelope = { $name } Env.

# General sampler
param-general-sampler-start = Start
param-general-sampler-end = End
param-general-sampler-fade-in = Fade in
param-general-sampler-fade-out = Fade out
param-general-sampler-mode = Playback
param-general-sampler-direction = Direction
param-general-sampler-forward = Forward
param-general-sampler-reverse = Reverse
param-general-sampler-root = Root note
param-general-sampler-slices = Slices
param-general-sampler-coarse = Coarse
param-general-sampler-fine = Fine
param-general-sampler-sync = Tempo sync
param-general-sampler-source-bpm = Source tempo (BPM)
param-general-sampler-gain = Gain
param-general-sampler-pan = Pan
param-general-sampler-attack = Attack
param-general-sampler-decay = Decay
param-general-sampler-sustain = Sustain
param-general-sampler-release = Release
param-general-sampler-filter = Filter
param-general-sampler-off = Off
param-general-sampler-low-pass = Low-pass
param-general-sampler-high-pass = High-pass
param-general-sampler-band-pass = Band-pass
param-general-sampler-cutoff = Cutoff
param-general-sampler-resonance = Resonance
param-general-sampler-filter-env = Env Amt.
param-general-sampler-filter-decay = Filter Dec.
param-general-sampler-lfo-shape = LFO shape
param-general-sampler-sine = Sine
param-general-sampler-triangle = Triangle
param-general-sampler-saw-up = Rising saw
param-general-sampler-saw-down = Falling saw
param-general-sampler-square = Square
param-general-sampler-sample-hold = Sample & hold
# General-Sampler LFO shape: from one random value to the next without steps.
param-general-sampler-smooth-random = Smooth random
param-general-sampler-lfo-rate = LFO rate
param-general-sampler-lfo-target = LFO target
param-general-sampler-lfo-depth = LFO depth
param-general-sampler-velocity-target = Velocity target
param-general-sampler-velocity-depth = Velocity depth
param-general-sampler-pitch = Pitch

## surf (`bundled-devices/surf/`), the wavetable instrument (#107). Oscillator B's octave and fine tune are volt's.

# surf: the wavetable of oscillator A.
param-surf-table-a = Table A

# surf: the wavetable of oscillator B.
param-surf-table-b = Table B

# surf: the position in the table of oscillator A; also a matrix destination.
param-surf-position-a = Position A

# surf: the position in the table of oscillator B; also a matrix destination.
param-surf-position-b = Position B

# surf: octave of oscillator A.
param-surf-a-oct = A Oct.

# surf: fine tune of oscillator A.
param-surf-a-fine = A Fine

# surf: the name above the switch between oscillator A and B.
label-surf-osc = Oscillator

# surf: factory wavetable.
choice-surf-table-basic = Basic Shapes

# surf: factory wavetable.
choice-surf-table-pulse = Pulse Width

# surf: factory wavetable.
choice-surf-table-sync = Sync

# surf: factory wavetable.
choice-surf-table-harmonics = Harmonics

# surf: factory wavetable.
choice-surf-table-odd-even = Odd–Even

# surf: factory wavetable.
choice-surf-table-organ = Organ

# surf: factory wavetable.
choice-surf-table-vowels = Vowels

# surf: factory wavetable.
choice-surf-table-choir = Choir

# surf: factory wavetable.
choice-surf-table-fm = FM

# surf: factory wavetable.
choice-surf-table-fold = Fold

# surf: factory wavetable.
choice-surf-table-bits = Bits

# surf: factory wavetable.
choice-surf-table-comb = Comb

# surf: factory wavetable.
choice-surf-table-glass = Glass

# surf: factory wavetable.
choice-surf-table-hollow = Hollow

# surf: factory wavetable.
choice-surf-table-resonance = Resonance

# surf: factory wavetable.
choice-surf-table-random = Random

## pixel (`bundled-devices/pixel/`), the chiptune instrument (#419). The note values (1/16, 1/8T …) are notation and stay in code.

# pixel: the oscillator's shape (also the vibrato's shape).
param-pixel-shape = Shape

# pixel: shape choice.
choice-pixel-shape-pulse = Pulse

# pixel: shape choice (also a vibrato shape).
choice-pixel-shape-triangle = Triangle

# pixel: shape choice, the drawn wave.
choice-pixel-shape-custom = Custom

# pixel: shape choice.
choice-pixel-shape-noise = Noise

# pixel: pulse width of the pulse shape.
param-pixel-pulse-width = Pulse Width

# pixel: noise mode.
param-pixel-noise = Noise

# pixel: noise mode choice, the long LFSR.
choice-pixel-noise-long = Long

# pixel: noise mode choice, the short LFSR loop.
choice-pixel-noise-short = Short

# pixel: the chip character of the output stage.
param-pixel-chip = Chip

# pixel: chip character.
choice-pixel-chip-clean = Clean

# pixel: chip character (a kind of machine, never a brand).
choice-pixel-chip-console = Console

# pixel: chip character (a kind of machine, never a brand).
choice-pixel-chip-handheld = Handheld

# pixel: chip character (a kind of machine, never a brand).
choice-pixel-chip-home = Home Computer

# pixel: band-limited steps on or off.
param-pixel-smooth = Smooth

# pixel: bit depth of the chip stage.
param-pixel-bits = Bits

# pixel: low pass of the chip stage.
param-pixel-lowpass = Low Pass

# pixel: octave offset.
param-pixel-octave = Octave

# pixel: semitone offset.
param-pixel-semitone = Semitone

# pixel: fine tuning in cents.
param-pixel-fine = Fine

# pixel: the sequence switch; also the name of one step sequence.
label-pixel-sequence = Sequence

# pixel: sequence switch entry, the volume sequence (short).
choice-pixel-seq-vol = Volume

# pixel: sequence switch entry, the arpeggio sequence.
choice-pixel-seq-arp = Arp

# pixel: sequence switch entry, the coarse pitch sequence.
choice-pixel-seq-pitch = Pitch

# pixel: sequence switch entry, the fine pitch sequence.
choice-pixel-seq-fine = Fine

# pixel: sequence switch entry, the shape sequence.
choice-pixel-seq-shape = Shape

# pixel: sequence switch entry, the pulse-width sequence (short).
choice-pixel-seq-pw = PW

# pixel: a sequence plays.
param-pixel-seq-on = On

# pixel: a sequence's length in steps.
param-pixel-seq-length = Length

# pixel: a sequence's loop start step.
param-pixel-seq-loop = Loop

# pixel: a sequence's loop end step (follows „Schleife“).
param-pixel-seq-loop-end = to

# pixel: a sequence's release step.
param-pixel-seq-release = Release

# pixel: a sequence's steps per second.
param-pixel-seq-tempo = Tempo

# pixel: the note value of a synced sequence step or vibrato cycle.
param-pixel-div = Note Value

# pixel: the amount of the volume, pitch and fine sequences.
param-pixel-amount = Amount

# pixel: sequence mode, values relative to the played note.
choice-pixel-mode-offset = Offset

# pixel: arpeggio mode, absolute notes (drums).
choice-pixel-mode-fixed = Fixed

# pixel: pitch and fine mode, the running sum of the steps.
choice-pixel-mode-cumulative = Cumulative

# pixel: voice mode.
choice-pixel-voice-poly = Poly

# pixel: voice mode.
choice-pixel-voice-mono = Mono

# pixel: voice mode, one channel cycling through the held notes.
choice-pixel-voice-chip-arp = Chip Arp

# pixel: number of voices in Poly mode.
param-pixel-voices = Voices

# pixel: legato in Mono mode.
param-pixel-legato = Legato

# pixel: a new note restarts the sequences.
param-pixel-retrigger = Retrigger

# pixel: order of the chip arpeggio.
param-pixel-order = Order

# pixel: chip arpeggio order choice.
choice-pixel-order-up = Up

# pixel: chip arpeggio order choice.
choice-pixel-order-down = Down

# pixel: chip arpeggio order choice, in the order the keys went down.
choice-pixel-order-played = As Played

# pixel: rate of the chip arpeggio.
param-pixel-arp-rate = Arp Rate

# pixel: the chip arpeggio follows the tempo.
param-pixel-arp-sync = Arp Sync

# pixel: note value of the synced chip arpeggio.
param-pixel-arp-div = Arp Value

# pixel: detune of the second channel (Duo).
param-pixel-duo = Duo

# pixel: mod wheel to vibrato depth.
param-pixel-wheel-vib = Mod→Vib.

# pixel: pressure to vibrato depth.
param-pixel-press-vib = Press→Vib.

# pixel: pressure to volume.
param-pixel-press-vol = Press→Vol.

# pixel: mod wheel to chip arpeggio rate.
param-pixel-wheel-arp = Mod→Arp

# pixel: vibrato shape choice.
choice-pixel-vib-sine = Sine

# pixel: vibrato shape choice.
choice-pixel-vib-square = Square

# pixel: vibrato shape choice, a triangle in steps.
choice-pixel-vib-steps = Steps

# pixel: vibrato depth.
param-pixel-depth = Depth

# pixel: vibrato delay after the note starts.
param-pixel-delay = Delay

# pixel: page with oscillator, chip stage and output.
page-pixel-sound = Sound

# pixel: page with the step sequences.
page-pixel-sequences = Sequences

# pixel: page with voice modes and vibrato.
page-pixel-play = Play

## pixel editor (#421): templates, step rows and graphs.

# pixel: the menu that loads a ready-made sequence or wave (an action, not a parameter).
label-pixel-template = Template

# pixel: volume template, a short pluck.
choice-pixel-template-pluck = Pluck

# pixel: volume template, a long decay.
choice-pixel-template-decay = Decay

# pixel: volume template, an accent that holds.
choice-pixel-template-hold = Hold

# pixel: volume template, a looped tremolo.
choice-pixel-template-tremolo = Tremolo

# pixel: volume template, echoes after the key is released.
choice-pixel-template-echo = Echo

# pixel: volume template, a slow swell.
choice-pixel-template-swell = Swell

# pixel: arpeggio template, a major triad.
choice-pixel-template-major = Major

# pixel: arpeggio template, a minor triad.
choice-pixel-template-minor = Minor

# pixel: arpeggio template, a major seventh chord.
choice-pixel-template-major-7 = Major 7

# pixel: arpeggio template, the note and its octave.
choice-pixel-template-octave = Octave

# pixel: arpeggio template, the note and its fifth.
choice-pixel-template-fifth = Fifth

# pixel: pitch template, a falling sweep.
choice-pixel-template-drop = Drop

# pixel: pitch template, a rising sweep.
choice-pixel-template-rise = Rise

# pixel: fine template, a looped wobble.
choice-pixel-template-wobble = Wobble

# pixel: shape template, noise then triangle.
choice-pixel-template-kick = Kick

# pixel: shape template, triangle then noise.
choice-pixel-template-snare = Snare

# pixel: pulse width template, a looped sweep through the widths.
choice-pixel-template-sweep = Sweep

# pixel: wave template.
choice-pixel-template-saw = Saw

# pixel: wave template.
choice-pixel-template-sine = Sine

# pixel: wave template, drawbar-like harmonics.
choice-pixel-template-organ = Organ

# pixel: wave template.
choice-pixel-template-bass = Bass

# pixel: wave template.
choice-pixel-template-bell = Bell

# pixel: wave template, a triangle in four steps.
choice-pixel-template-steps = Steps

# pixel: row of the shape sequence (sheet 03), at most four characters.
label-pixel-row-pulse = Pul

# pixel: row of the shape sequence.
label-pixel-row-triangle = Tri

# pixel: row of the shape sequence, the drawn wave.
label-pixel-row-custom = Cus

# pixel: row of the shape sequence, long noise.
label-pixel-row-noise-long = N L

# pixel: row of the shape sequence, short noise.
label-pixel-row-noise-short = N S

# pixel: title of the wave graph; the host appends the shape („Welle · Puls“).
graph-title-pixel-wave = Wave

# pixel: title of the chip stage graph; the host appends the character.
graph-title-pixel-chip = Chip

# pixel: title of the step editor, $seq is the selected sequence.
graph-title-pixel-sequence = Sequence · { $seq }

# pixel: title of the vibrato graph; the host appends the shape.
graph-title-pixel-vibrato = Vibrato

# pixel: accessible description of the wave graph.
label-pixel-wave-description = One period of the wave, 32 samples of 16 levels

# pixel: accessible description of the chip stage graph.
label-pixel-chip-description = A sine through the chip stage's bits and rate

# pixel: accessible description of the step editor.
label-pixel-sequence-description = Step values of the selected sequence

# pixel: accessible description of the vibrato graph.
label-pixel-vibrato-description = Vibrato shape with delay and fade

## kessel (`crates/bundled-devices/kessel/`).

# kessel: a parameter's full name for automation and the parameter list, $part is the part („Bassdrum“, „Tom 2“), $name the parameter's name on the card.
param-kessel-qualified = { $part } { $name }

# kessel: model switch of a part (acoustic or analog).
param-kessel-model = Model

# kessel: tuning of a part in semitones.
param-kessel-tuning = Tuning

# kessel: level of a part.
param-kessel-level = Level

# kessel: diameter of a drum in inches.
param-kessel-size = Size

# kessel: how far the pitch falls after a hard hit.
param-kessel-pitch-drop = Pitch Drop

# kessel: thickness of the batter head.
param-kessel-head = Head

# kessel: the kick's resonant head (closed, ported, none).
param-kessel-reso-head = Reso Head

# kessel: tuning of the kick's resonant head against the batter head.
param-kessel-reso-tuning = Reso Tuning

# kessel: damping of a drum head.
param-kessel-damping = Damping

# kessel: level of the kick's shell resonances.
param-kessel-shell-resonance = Shell Ring

# kessel: material of the snare shell.
param-kessel-shell = Shell

# kessel: the kick's beater (felt, wood, plastic).
param-kessel-beater = Beater

# kessel: where the stick or beater hits, from the center to the edge.
param-kessel-strike = Strike Point

# kessel: distance of the close microphone.
param-kessel-mic = Mic Distance

# kessel: snare depth in inches; also the depth of an analog pitch envelope.
param-kessel-depth = Depth

# kessel: level of the snare head's upper modes.
param-kessel-overtones = Overtones

# kessel: tension of the snare wires.
param-kessel-wire-tension = Wire Tension

# kessel: amount of the snare wires' buzz.
param-kessel-wires = Wires

# kessel: ring of the snare rim on rimshots and cross-sticks.
param-kessel-rim-tone = Rim Tone

# kessel: weight of the stick.
param-kessel-stick = Stick Weight

# kessel: number of clappers.
param-kessel-hands = Hands

# kessel: timing spread of the clappers or bursts; also the frequency spread of an analog cymbal.
param-kessel-spread = Spread

# kessel: the cavity between the palms, from darker to brighter.
param-kessel-cavity = Cavity

# kessel: click of the analog kick.
param-kessel-click = Click

# kessel: decay of a part.
param-kessel-decay = Decay

# kessel: saturation of the analog kick.
param-kessel-drive = Drive

# kessel: tone filter of the analog kick.
param-kessel-tone = Tone

# kessel: frequency ratio of the analog snare's two resonators.
param-kessel-interval = Interval

# kessel: noise level of an analog part.
param-kessel-noise = Noise

# kessel: decay of the analog snare's noise.
param-kessel-noise-decay = Noise Decay

# kessel: brightness of a part.
param-kessel-brightness = Brightness

# kessel: how far the hi-hat opens on an open hit.
param-kessel-opening = Opening

# kessel: foot pressure on the closed hi-hat.
param-kessel-pressure = Pressure

# kessel: level of the hi-hat pedal chick.
param-kessel-pedal = Pedal

# kessel: closed hi-hat played with the stick tip or its shoulder.
param-kessel-tip = Tip–Shoulder

# kessel: decay of the analog hi-hat's closed sound.
param-kessel-closed = Closed

# kessel: decay of the analog hi-hat's open sound.
param-kessel-open = Open

# kessel: level of the ride bell.
param-kessel-bell = Bell

# kessel: sizzle of the ride's rivets.
param-kessel-rivets = Rivets

# kessel: tuning of the whole kit.
param-kessel-kit-tuning = Kit Tuning

# kessel: how strongly velocity changes the strike force.
param-kessel-dynamics = Dynamics

# kessel: stereo image from the drummer's or the audience's side.
param-kessel-perspective = Perspective

# kessel: level of the overhead microphones.
param-kessel-overheads = Overheads

# kessel: level of the kit room.
param-kessel-room = Room

# kessel: size of the kit room.
param-kessel-room-size = Room Size

# kessel: model switch, the acoustic model.
choice-kessel-model-acoustic = Acoustic

# kessel: model switch, the analog circuit.
choice-kessel-model-analog = Analog

# kessel: the kick's two-operator phase modulation model and its controls.
choice-kessel-model-fm = FM
label-kessel-fm-ratio = Ratio
label-kessel-fm-modulation = Modulation
label-kessel-fm-mod-decay = Modulation decay
label-kessel-fm-feedback = Feedback
label-kessel-card-fm-feedback = Feedback
label-kessel-card-fm-modulation = Mod.
label-kessel-card-fm-mod-decay = Mod time

# kessel: resonant head without a port.
choice-kessel-head-closed = Closed

# kessel: resonant head with a port.
choice-kessel-head-ported = Ported

# kessel: no resonant head.
choice-kessel-head-none = None

# kessel: felt beater.
choice-kessel-beater-felt = Felt

# kessel: wooden beater.
choice-kessel-beater-wood = Wood

# kessel: plastic beater.
choice-kessel-beater-plastic = Plastic

# kessel: wooden snare shell.
choice-kessel-shell-wood = Wood

# kessel: brass snare shell.
choice-kessel-shell-brass = Brass

# kessel: steel snare shell.
choice-kessel-shell-steel = Steel

# kessel: stereo image from the drummer's seat (hi-hat left).
choice-kessel-perspective-drummer = Drummer

# kessel: stereo image from the audience (hi-hat right).
choice-kessel-perspective-audience = Audience

# kessel: page and tab of the kit bus.
page-kessel-kit = Kit

# kessel: page, tab and pad of the kick.
page-kessel-kick = Kick

# kessel: page, tab and pad of the snare.
page-kessel-snare = Snare

# kessel: page, tab and pad of the hi-hat.
page-kessel-hats = Hi-hat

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
label-kessel-cross-stick = Cross-stick

# kessel: snare articulation and step row, the hand clap.
label-kessel-clap = Clap

# kessel: hi-hat articulation and step row, the pedal chick.
label-kessel-pedal = Pedal

# kessel: ride articulation and step row, the bell.
label-kessel-bell = Bell

# kessel: the card's texts where a part's parameter name does not fit one cell (52 points of
# `type.device-label`); the full name stays in every other view (#580).
# kessel card: the overhead level on the kit page.
label-kessel-card-overheads = Overhead
# kessel card: the kit's sympathetic resonance and the analog hi-hat's resonance.
label-kessel-card-resonance = Reso
# kessel card: the kick's resonant head.
label-kessel-card-reso-head = Reso
# kessel card: the kick's resonant head tuning.
label-kessel-card-reso-tuning = Reso Tn.
# kessel card: the kick's shell ring.
label-kessel-card-shell-ring = Shell Ring
# kessel card: the kick's microphone distance.
label-kessel-card-mic = Mic Dist.
# kessel card: the strike point of kick, snare and toms.
label-kessel-card-strike = Strike
# kessel card: the snare wires' tension.
label-kessel-card-wire-tension = Tension
# kessel card: the snare's rim tone.
label-kessel-card-rim-tone = Rim Tone
# kessel card: the stick weight on the snare.
label-kessel-card-stick = Stick
# kessel card: the analog snare's noise decay.
label-kessel-card-noise-decay = Tail
# kessel card: the brightness of a part.
label-kessel-card-brightness = Bright
# kessel card: the analog clap's brightness.
label-kessel-card-clap-tone = Clap Tone
# kessel card: the analog clap's decay.
label-kessel-card-clap-decay = Clap Time
# kessel card: the hi-hat's stick part, tip to shoulder.
label-kessel-card-tip = Stick Part

## Forte
forte-model = Model
forte-hardness = Hardness
forte-wood = Wood
forte-distance = Distance
forte-position = Position
forte-character = Character
forte-age = Wear
forte-dynamics = Dynamics
forte-curve = Curve
forte-decay = Decay
forte-brightness = Brightness
forte-resonance = Resonance
forte-damper = Damping
forte-noise = Noise
forte-release = Release
forte-drive = Drive
forte-tone = Tone
forte-depth = Depth
forte-stereo = Stereo
forte-rate = Rate
forte-volume = Volume
forte-mechanism = Mechanism
forte-amp = Amplifier
forte-tremolo = Tremolo
forte-hammer = Hammer
forte-bar = Tine
forte-reed = Reed
forte-mute = Damper
forte-pickup = Pickup
forte-strike = Strike
forte-tine-model = Tine
forte-reed-model = Reed
forte-combo = Stereo combo

forte-left = L
forte-right = R
forte-upper-handle = Move upper pickup
forte-lower-handle = Move lower pickup
forte-handle = Move pickup
forte-upright-model = Upright
forte-felt = Felt
forte-spread = Spread
forte-stiffness = Stiffness
forte-coupling = Coupling
forte-body = Body
forte-warmth = Warmth
forte-width = Width
forte-tail = Tail
forte-strings = Strings
forte-soundboard = Soundboard

## Pipe
pipe-manual = Manual
pipe-pedal = Pedal
pipe-tone = Tone
pipe-on = On
pipe-soft = Soft
pipe-caption-principal = Principal
pipe-caption-octave = Octave
pipe-caption-mixture = Mixture
pipe-caption-nazard = Nazard
pipe-caption-tierce = Tierce
pipe-caption-gamba = Gamba
pipe-caption-trumpet = Trumpet
pipe-model = Model
pipe-volume = Volume
pipe-expression = Expression
pipe-tuning = Tuning
pipe-split = Split
pipe-touch = Touch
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
pipe-percussion = Percussion
pipe-perc-harmonic = Harmonic
pipe-perc-soft = Perc. soft
pipe-perc-fast = Perc. fast
pipe-scanner = Vibrato
pipe-click = Key click
pipe-leakage = Leakage
pipe-tab-16 = 16′
pipe-tab-8 = 8′
pipe-tab-4 = 4′
pipe-tab-2 = 2′
pipe-reed = Reed
pipe-brightness = Brightness
pipe-vibrato-depth = Vibrato depth
pipe-vibrato-rate = Vibrato rate
pipe-bass-16 = Bass 16′
pipe-bass-8 = Bass 8′
pipe-bass-level = Bass level
pipe-drive = Drive
pipe-rotor-speed = Rotor
pipe-card-speed = Speed
pipe-rotor-acceleration = Acceleration
pipe-rotor-balance = Horn/drum
pipe-rotor-mics = Mics
pipe-rotor-off = Rotor off
pipe-register = Stops
pipe-works = Works
pipe-works-generator = Generator
pipe-works-amplifier = Amplifier
pipe-works-tremulant = Tremulant
pipe-works-noise = Noise
pipe-works-lower-reeds = Lower reeds
pipe-tonewheel = Tonewheel
pipe-transistor = Transistor
pipe-off = Off
pipe-second = Second
pipe-third = Third
pipe-scanner-v1 = V1
pipe-scanner-v2 = V2
pipe-scanner-v3 = V3
pipe-scanner-c1 = C1
pipe-scanner-c2 = C2
pipe-scanner-c3 = C3
pipe-stop = Stop
pipe-slow = Slow
pipe-fast = Fast
pipe-card-volume = Volume
pipe-card-expression = Expr.
pipe-card-leakage = Leakage
pipe-card-brightness = Bright
pipe-card-vibrato-depth = Vib. depth
pipe-card-vibrato-rate = Vib. rate
pipe-card-bass-level = Bass
pipe-card-rotor-acceleration = Ramp
pipe-card-rotor-balance = Balance

# Pipe – pipes
pipe-pipes = Pipes
pipe-wind = Wind
pipe-voicing = Voicing
pipe-stop-principal-8 = Principal 8′
pipe-stop-octave-4 = Octave 4′
pipe-stop-fifteenth-2 = Fifteenth 2′
pipe-stop-mixture = Mixture IV
pipe-stop-stopped-8 = Stopped Diapason 8′
pipe-stop-chimney-4 = Chimney Flute 4′
pipe-stop-nazard-2-2-3 = Nazard 2⅔′
pipe-stop-tierce-1-3-5 = Tierce 1⅗′
pipe-stop-gamba-8 = Gamba 8′
pipe-stop-trumpet-8 = Trumpet 8′
pipe-stop-cromorne-8 = Cromorne 8′
pipe-stop-subbass-16 = Subbass 16′
pipe-stop-octave-bass-8 = Octave Bass 8′
pipe-stop-trombone-16 = Trombone 16′
pipe-caption-fifteenth = Fifteenth
pipe-caption-stopped = Stopped
pipe-caption-chimney = Chimney
pipe-caption-cromorne = Cromorne
pipe-caption-subbass = Subbass
pipe-caption-octave-bass = Octave Bass
pipe-caption-trombone = Trombone
pipe-scale = Scale
pipe-chiff = Chiff
pipe-noise = Wind noise
pipe-wind-pressure = Wind pressure
pipe-wind-stability = Wind stability
pipe-tremulant-depth = Tremulant depth
pipe-tremulant-rate = Tremulant rate
pipe-swell = Swell box
pipe-temperament = Temperament
pipe-temperament-key = Key
pipe-equal = Equal
pipe-werckmeister = Werckmeister III
pipe-meantone = Meantone
pipe-kirnberger = Kirnberger III
pipe-vallotti = Vallotti
pipe-distance = Distance
pipe-case = Case
pipe-choir = Choir
pipe-nave = Nave
pipe-card-wind-stability = Stability
pipe-card-tremulant-depth = Depth
pipe-card-tremulant-rate = Trem. rate
pipe-card-pipe-noise = Noise
pipe-card-wind-pressure = Pressure
pipe-card-pipe-chiff = Chiff
pipe-accordion = Accordion
pipe-build-accordion = Accordion build
pipe-harmonium = Harmonium
pipe-acc-reeds = Reeds
pipe-acc-register = Register
pipe-acc-bass-register = Bass register
pipe-acc-musette = Musette
pipe-acc-cassotto = Cassotto
pipe-acc-response = Response
pipe-acc-air = Air
pipe-acc-key-noise = Key noise
pipe-acc-breathing = Breathing
pipe-acc-reversal = Bellows reversal
pipe-acc-bellows = Bellows
pipe-acc-build = Build
pipe-acc-bassoon = Bassoon
pipe-acc-clarinet = Clarinet
pipe-acc-piccolo = Piccolo
pipe-acc-oboe = Oboe
pipe-acc-bandoneon = Bandoneon
pipe-acc-violin = Violin
pipe-acc-organ = Organ
pipe-acc-master = Master
pipe-acc-bass = Bass
pipe-acc-contrabass = Contrabass
pipe-acc-bright = Bright
pipe-acc-automatic = Automatic
pipe-acc-card-key-noise = Key noise
pipe-acc-card-response = Response

# Kessel anatomy canvas and its controls.
kessel-canvas-acoustic = Acoustic
kessel-canvas-analog = Analog
kessel-canvas-fm = FM
kessel-canvas-detail = Detail
kessel-canvas-part = Load part
kessel-canvas-strike = Strike
kessel-canvas-hit = Hit
kessel-canvas-closed = Closed
kessel-canvas-open = Open
kessel-canvas-plate = Cymbal
kessel-canvas-head = Batter head
kessel-canvas-shell = Shell
kessel-canvas-cavity = Air cavity
kessel-canvas-trigger = Trigger
kessel-canvas-resonator = Resonator
kessel-canvas-saturation = Saturation
kessel-canvas-pitch = Pitch
kessel-canvas-filter = Filter
kessel-canvas-noise = Noise
kessel-canvas-vca = VCA
kessel-canvas-envelope = Envelope
kessel-canvas-modulator = Modulator
kessel-canvas-carrier = Carrier
kessel-canvas-mixer = Mixer
kessel-canvas-output = Output
kessel-canvas-oscillators = Oscillators
kessel-canvas-articulation = Articulation
kessel-canvas-short-rim = Rim
kessel-canvas-short-crossstick = Cross

quartett-model = Model
quartett-model-choice-0 = Violin
quartett-model-choice-1 = Viola
quartett-model-choice-2 = Cello
quartett-model-choice-3 = Double bass
quartett-volume = Volume
quartett-dynamics = Dynamics
quartett-auto-dynamics = Auto dynamics
quartett-tuning = Tuning
quartett-players = Players
quartett-players-choice-0 = Solo
quartett-players-choice-1 = Duo
quartett-width = Width
quartett-articulation = Articulation
quartett-articulation-choice-0 = Arco
quartett-articulation-choice-1 = Spiccato
quartett-articulation-choice-2 = Tremolo
quartett-articulation-choice-3 = Pizzicato
quartett-articulation-choice-4 = Col legno
quartett-articulation-choice-5 = Harmonics
quartett-articulation-choice-6 = Endless
quartett-key-switches = Key switches
quartett-string-auto = String
quartett-string-auto-choice-0 = Auto
quartett-string-auto-choice-1 = IV
quartett-string-auto-choice-2 = III
quartett-string-auto-choice-3 = II
quartett-string-auto-choice-4 = I
quartett-open-strings = Open strings
quartett-open-strings-choice-0 = Avoid
quartett-open-strings-choice-1 = Allow
quartett-portamento-threshold = Portamento threshold
quartett-portamento-time = Portamento time
quartett-bend-range = Bend range
quartett-vibrato = Vibrato
quartett-vibrato-rate = Vibrato rate
quartett-vibrato-onset = Vibrato onset
quartett-tremolo-rate = Tremolo rate
quartett-tremolo-sync = Tremolo sync
quartett-tremolo-sync-choice-0 = Free
quartett-tremolo-sync-choice-1 = 1/16
quartett-tremolo-sync-choice-2 = 1/32
quartett-spiccato-length = Spiccato length
quartett-release = Release
quartett-release-choice-0 = Short
quartett-release-choice-1 = Natural
quartett-release-choice-2 = Long
quartett-pressure = Pressure
quartett-contact-point = Contact point
quartett-bow-noise = Bow noise
quartett-attack = Attack
quartett-strings = Strings
quartett-strings-choice-0 = Gut
quartett-strings-choice-1 = Synthetic
quartett-strings-choice-2 = Steel
quartett-pluck-position = Pluck position
quartett-snap = Snap
quartett-mute = Mute
quartett-resonance = Coupling
quartett-wolf = Wolf
quartett-body = Tone
quartett-perspective = Perspective
quartett-perspective-choice-0 = Close
quartett-perspective-choice-1 = Room
quartett-perspective-choice-2 = Hall
quartett-play = Playing
quartett-bow = Bow
quartett-instrument = Instrument
quartett-corpus = Body
quartett-card-portamento-time = Glide
quartett-card-vibrato-rate = Vib rate
quartett-card-vibrato-onset = Onset
quartett-card-tremolo-rate = Tremolo
quartett-card-spiccato-length = Spiccato
quartett-card-contact-point = Contact
quartett-card-bow-noise = Noise
quartett-card-bend-range = Bend
quartett-card-pluck-position = Pluck
quartett-card-body = Tone
quartett-card-key-switches = Key switches

## Quartett · device canvas
quartett-view-control = Control
quartett-view-frog = Frog
quartett-view-tip = Tip
quartett-view-down = Down-bow
quartett-view-up = Up-bow
quartett-view-length = Scale { $mm } mm · Bow { $cm } cm
quartett-view-hand = Position { $number }
quartett-view-string = String { $name }, position { $position }
quartett-view-finger = Finger { $number }
quartett-view-harmonic = Harmonic node
quartett-view-open = Open string
quartett-view-status = Articulation { $name }
quartett-view-bridge = Bridge
quartett-view-board = Board
quartett-view-helmholtz = Helmholtz
quartett-view-surface = Surface
quartett-view-crunch = Crunch
quartett-view-modes = Body modes
quartett-view-hill = Bridge hill
quartett-view-wolf-note = Wolf { $note }
quartett-view-strings-part = Strings
quartett-view-card-art = Artic.
quartett-view-card-auto = Auto dyn.
quartett-view-card-perspective = Persp.
quartett-view-card-threshold = Thresh.
quartett-view-response = Body response from 40 Hz to 8 kHz
quartett-view-peak = { $mode } at { $frequency } Hz
quartett-view-partials = Partials of string { $name }, fundamental { $frequency } Hz

# Wind
wind-player = Player
wind-instrument = Instrument
wind-space = Room
wind-jazz = Jazz
wind-close = Close
wind-hall = Hall
wind-voices = Voices
wind-voices-choice-0 = Mono
wind-voices-choice-1 = Poly
wind-polyphony = Polyphony
wind-spread = Spread
wind-volume = Volume
wind-tuning = Tuning
wind-source = Breath source
wind-source-choice-0 = Auto
wind-source-choice-1 = MIDI
wind-source-choice-2 = Knob
wind-controller = Breath controller
wind-controller-choice-0 = CC 2
wind-controller-choice-1 = CC 11
wind-controller-choice-2 = CC 1
wind-controller-choice-3 = Channel
wind-controller-choice-4 = Key
wind-breath = Breath
wind-midi-expression = Expression
wind-midi-modulation = Modulation
wind-curve = Breath curve
wind-dynamics = Dynamics
wind-swell = Swell
wind-breathing = Breathing
wind-tongue = Tonguing
wind-legato = Legato
wind-legato-choice-0 = Overlap
wind-legato-choice-1 = Always
wind-legato-choice-2 = Off
wind-glide = Portamento
wind-glide-mode = Portamento mode
wind-glide-mode-choice-0 = Off
wind-glide-mode-choice-1 = Legato
wind-glide-mode-choice-2 = Always
wind-priority = Note priority
wind-priority-choice-0 = Last
wind-priority-choice-1 = Highest
wind-priority-choice-2 = Lowest
wind-bend = Bend range
wind-vib-type = Vibrato type
wind-vib-type-choice-0 = Breath
wind-vib-type-choice-1 = Jaw
wind-vib-type-choice-2 = Lips
wind-vibrato = Vibrato depth
wind-rate = Vibrato rate
wind-delay = Delay
wind-wheel = Vibrato source
wind-wheel-choice-0 = Auto
wind-wheel-choice-1 = Wheel
wind-noise = Breath noise
wind-growl = Growl
wind-flutter = Flutter tongue
wind-intonation = Intonation
wind-distance = Distance
wind-axis = Axis
wind-room = Room
wind-width = Width
wind-ww-exciter = Exciter
wind-ww-exciter-choice-0 = Single
wind-ww-exciter-choice-1 = Double
wind-ww-exciter-choice-2 = Air jet
wind-jet-length = Jet length
wind-jet-offset = Jet offset
wind-coverage = Coverage
wind-air = Air
wind-ww-size = Size
wind-ww-taper = Taper
wind-ww-width = Bore width
wind-ww-colour = Tone color
wind-ww-reed = Reed
wind-ww-opening = Opening
wind-ww-lip = Lip pressure
wind-ww-damping = Damping
wind-card-polyphony = Limit
wind-card-curve = Curve
wind-card-bend = Bend
wind-card-delay = Delay
wind-card-noise = Noise
wind-card-flutter = Flutter
wind-card-intonation = Drift
wind-card-glide-mode = Glide mode
wind-card-controller = Controller
wind-card-vib-type = Type
wind-card-wheel = Vib. source
wind-card-ww-damping = Damping
wind-card-vibrato = Vibrato
wind-card-rate = Rate
wind-card-ww-lip = Lips
wind-card-priority = Priority
wind-card-glide = Glide
wind-card-jet-length = Jet length
wind-card-jet-offset = Jet offset
wind-card-ww-exciter = Exciter
wind-model = Model
wind-model-choice-0 = Wood
wind-model-choice-1 = Brass
wind-br-size = Size
wind-profile = Bore
wind-bell = Bell
wind-cup = Mouthpiece
wind-valves = Mechanism
wind-valves-choice-0 = 3 valves
wind-valves-choice-1 = 4 valves
wind-valves-choice-2 = Slide
wind-lips = Lips
wind-tension = Tension
wind-brassiness = Brassiness
wind-mute = Mute
wind-mute-choice-0 = Off
wind-mute-choice-1 = Straight
wind-mute-choice-2 = Cup
wind-mute-choice-3 = Harmon
wind-mute-choice-4 = Plunger
wind-opening = Opening
wind-stop = Stopping
wind-valve-time = Valve time
wind-slide-mode = Slide legato
wind-slide-mode-choice-0 = Glide
wind-slide-mode-choice-1 = Tongue
# Wind, design B, canvas and part menus.
wind-view-exciter = Exciter
# Wind, design B, canvas and part menus.
wind-view-bore = Bore
# Wind, design B, canvas and part menus.
wind-view-valves = Valves
# Wind, design B, canvas and part menus.
wind-view-range = Range
# Wind, design B, canvas and part menus.
wind-view-register = Register
# Wind, design B, canvas and part menus.
wind-view-harmonic = Harmonic
# Wind, design B, canvas and part menus.
wind-view-threshold = Threshold
# Wind, design B, canvas and part menus.
wind-view-auto = Automatic
# Wind, design B, canvas and part menus.
wind-view-parameter = Parameter
# Wind, design B, canvas and part menus.
wind-view-holes = Tone holes
# Wind, design B, canvas and part menus.
wind-view-clarinet = Clarinet
# Wind, design B, canvas and part menus.
wind-view-soprano = Soprano Sax
# Wind, design B, canvas and part menus.
wind-view-alto = Alto Sax
# Wind, design B, canvas and part menus.
wind-view-tenor = Tenor Sax
# Wind, design B, canvas and part menus.
wind-view-baritone = Baritone Sax
# Wind, design B, canvas and part menus.
wind-view-oboe = Oboe
# Wind, design B, canvas and part menus.
wind-view-bassoon = Bassoon
# Wind, design B, canvas and part menus.
wind-view-hybrid = Reed Hybrid
# Wind, design B, canvas and part menus.
wind-view-trumpet = Trumpet
# Wind, design B, canvas and part menus.
wind-view-flugel = Flugelhorn
# Wind, design B, canvas and part menus.
wind-view-trombone = Trombone
# Wind, design B, canvas and part menus.
wind-view-horn = Horn
# Wind, design B, canvas and part menus.
wind-view-tuba = Tuba
# Wind, design B, canvas and part menus.
wind-view-flute = Flute
# Wind, design B, canvas and part menus.
wind-view-bass-flute = Bass Flute

# Pick, acoustic guitar controls (#614).
pick-playing = Playing
# Pick, acoustic guitar controls (#614).
pick-strings = Strings
# Pick, acoustic guitar controls (#614).
pick-body = Body
# Pick, acoustic guitar controls (#614).
pick-volume = Volume
# Pick, acoustic guitar controls (#614).
pick-tuning = Tuning
# Pick, acoustic guitar controls (#614).
pick-articulation = Articulation
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-0 = Normal
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-1 = Palm Mute
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-2 = Harmonic
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-3 = Dead Note
# Pick, acoustic guitar controls (#614).
pick-articulation-choice-4 = Slide
# Pick, acoustic guitar controls (#614).
pick-pluck = Pluck
# Pick, acoustic guitar controls (#614).
pick-pluck-choice-0 = Finger
# Pick, acoustic guitar controls (#614).
pick-pluck-choice-1 = Nail
# Pick, acoustic guitar controls (#614).
pick-pluck-choice-2 = Pick
# Pick, acoustic guitar controls (#614).
pick-hardness = Hardness
# Pick, acoustic guitar controls (#614).
pick-point = Pluck point
# Pick, acoustic guitar controls (#614).
pick-variation = Variation
# Pick, acoustic guitar controls (#614).
pick-noises = Noises
# Pick, acoustic guitar controls (#614).
pick-bend-range = Bend range
# Pick, acoustic guitar controls (#614).
pick-vibrato-rate = Vibrato rate
# Pick, acoustic guitar controls (#614).
pick-let-ring = Let Ring
# Pick, acoustic guitar controls (#614).
pick-string-tuning = String tuning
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
pick-string-tuning-choice-5 = Half Down
# Pick, acoustic guitar controls (#614).
pick-capo = Capo
# Pick, acoustic guitar controls (#614).
pick-position = Position
# Pick, acoustic guitar controls (#614).
pick-open-strings = Open Strings
# Pick, acoustic guitar controls (#614).
pick-strum = Strum
# Pick, acoustic guitar controls (#614).
pick-window = Window
# Pick, acoustic guitar controls (#614).
pick-strum-time = Strum time
# Pick, acoustic guitar controls (#614).
pick-direction = Direction
# Pick, acoustic guitar controls (#614).
pick-direction-choice-0 = Auto
# Pick, acoustic guitar controls (#614).
pick-direction-choice-1 = Down
# Pick, acoustic guitar controls (#614).
pick-direction-choice-2 = Up
# Pick, acoustic guitar controls (#614).
pick-grid = Grid
# Pick, acoustic guitar controls (#614).
pick-grid-choice-0 = Eighth
# Pick, acoustic guitar controls (#614).
pick-grid-choice-1 = Sixteenth
# Pick, acoustic guitar controls (#614).
pick-muted = Muted strings
# Pick, acoustic guitar controls (#614).
pick-legato = Legato
# Pick, acoustic guitar controls (#614).
pick-legato-choice-0 = Off
# Pick, acoustic guitar controls (#614).
pick-legato-choice-1 = Hammer-On
# Pick, acoustic guitar controls (#614).
pick-legato-choice-2 = Slide
# Pick, acoustic guitar controls (#614).
pick-slide-time = Slide time
# Pick, acoustic guitar controls (#614).
pick-mute = Mute depth
# Pick, acoustic guitar controls (#614).
pick-build = Build
# Pick, acoustic guitar controls (#614).
pick-build-choice-0 = Classical
# Pick, acoustic guitar controls (#614).
pick-build-choice-1 = Steel
# Pick, acoustic guitar controls (#614).
pick-build-choice-2 = Twelve-String
# Pick, acoustic guitar controls (#614).
pick-age = String age
# Pick, acoustic guitar controls (#614).
pick-resonance = Resonance
# Pick, acoustic guitar controls (#614).
pick-buzz = Buzz
# Pick, acoustic guitar controls (#614).
pick-mic = Mic
# Pick, acoustic guitar controls (#614).
pick-mic-choice-0 = Soundhole
# Pick, acoustic guitar controls (#614).
pick-mic-choice-1 = Fretboard
# Pick, acoustic guitar controls (#614).
pick-mic-choice-2 = Bridge Piezo
# Pick, acoustic guitar controls (#614).
pick-distance = Distance
# Pick, acoustic guitar controls (#614).
pick-card-point = Point
# Pick, acoustic guitar controls (#614).
pick-card-vibrato-rate = Vibrato
# Pick, acoustic guitar controls (#614).
pick-card-bend-range = Bend
# Pick, acoustic guitar controls (#614).
pick-card-noises = Noises
# Pick, acoustic guitar controls (#614).
pick-card-capo = Capo
# Pick, acoustic guitar controls (#614).
pick-card-age = Age
# Pick, acoustic guitar controls (#614).
pick-card-mute = Mute
# Pick, acoustic guitar controls (#614).
pick-card-slide-time = Slide

pick-model = Model
pick-model-choice-0 = Acoustic
pick-model-choice-1 = Electric
pick-model-choice-2 = Bass
pick-pickup-select = Pickup
pick-pickup-select-choice-0 = Neck
pick-pickup-select-choice-1 = Neck + mid
pick-pickup-select-choice-2 = Middle
pick-pickup-select-choice-3 = Mid + bridge
pick-pickup-select-choice-4 = Bridge
pick-pickup-type = Type
pick-pickup-type-choice-0 = Single Coil
pick-pickup-type-choice-1 = Humbucker
pick-tone = Tone
pick-bass-pickup = Bass pickup
pick-bass-pickup-choice-0 = Neck
pick-bass-pickup-choice-1 = Both
pick-bass-pickup-choice-2 = Bridge
pick-winding = Winding
pick-winding-choice-0 = Roundwound
pick-winding-choice-1 = Flatwound
pick-bass-build = Bass strings
pick-bass-build-choice-0 = Four strings
pick-bass-build-choice-1 = Five strings
pick-amp = Amp
pick-amp-choice-0 = Clean
pick-amp-choice-1 = Crunch
pick-amp-choice-2 = Lead
pick-gain = Gain
pick-bass = Bass
pick-mid = Mid
pick-treble = Treble
pick-cabinet = Cabinet
pick-cabinet-choice-0 = 1 × 12
pick-cabinet-choice-1 = 2 × 12
pick-cabinet-choice-2 = 4 × 12
pick-mic-axis = Axis
pick-output = Output
pick-output-choice-0 = DI
pick-output-choice-1 = Amp
pick-output-choice-2 = Mix
pick-drive = Drive
pick-amp-off = Amp off
pick-profile = Plectrum
pick-profile-choice-0 = Base
pick-profile-choice-1 = Mild
pick-profile-choice-2 = Deep
# Pick, design B, instrument page (#616).
pick-view-guitar = Guitar
# Pick, design B, instrument page (#616).
pick-view-instrument = Instrument
# Pick, design B, instrument page (#616).
pick-view-string = String
# Pick, design B, instrument page (#616).
pick-view-fret = fret
# Pick, design B, instrument page (#616).
pick-view-capo = Capo
# Pick, design B, instrument page (#616).
pick-view-open = Open
# Pick, design B, instrument page (#616).
pick-view-style = Style
# Pick, design B, instrument page (#616).
pick-view-enabled = Capo on
# Pick, design B, instrument page (#616).
pick-view-pickup = Pickup
# Pick, design B, instrument page (#616).
pick-view-play = Playing
