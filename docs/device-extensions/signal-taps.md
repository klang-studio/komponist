# CLAP signal taps

A plugin can expose mono samples for a spectrum, detector levels in dBFS,
gain reduction in positive dB, an audio asset's playhead, pad activity, step positions, or live values
for a [device canvas](device-display.md). The host draws these layers as described by
[device layout](layout.md). The [C header](clap-signal-taps.h) defines
the optional `org.klang-studio.komponist.signal-taps` extension.

The host calls `count` and `info` on the main thread after initialization.
The ordered inventory contains one to four streams and is fixed for the
instance. Each key starts with a lowercase ASCII letter and can contain lowercase
letters, digits, hyphens and underscores. It is at most 32 bytes, followed by
zero padding when shorter. `info` writes a descriptor and returns 1.
`audio_frames_per_sample` specifies a fixed cadence from 1 to 2048 audio frames. A nonzero `reference_rate` scales the interval
by the nearest whole ratio of the actual audio rate to that reference, with
a minimum multiplier of one.
`capacity` requests a host history of 2 to 65,536 samples. The host rounds it up
to a power of two.

The host calls `begin` before processing a block while a view has an active
lease. Each set bit selects the corresponding index from the inventory.
After processing, `read` writes the selected stream's finite samples in time
order and returns their count. A return of zero indicates no new samples.
The supplied writable capacity is at most 2048 samples per stream. Both calls
run on the audio thread, with storage allocated before processing. Plugins
should collect data only for the requested interval. With no leased stream,
the host skips both callbacks and does not copy any samples.

A graph's optional `signal_taps` object maps layer roles to inventory keys.
An EQ or a filter can bind `spectrum` to a spectrum source. A compressor can bind `level` to
a level history. A gain-reduction history can bind `level` and `reduction`.
A vertical gain-reduction meter uses `reduction_tap` to name a reduction stream.
A waveform with an `asset_slot` can bind `playhead` to a playhead-position stream.
Report the latest source position as a fraction from 0 to 1, or −1 when idle.
A playhead producer can report just the latest position after each leased block.
The host hides idle, out-of-range and stale positions.
Missing streams leave the corresponding data layer empty. The existing
[audio meter extension](audio-meter.md) remains available for level meters.

A pad bank can bind `activity_tap` to a pad activity stream. It reports a
complete frame of 19 finite values after each leased block. The first two are
the low and high unsigned 16-bit halves of a hit counter as exact floats. The
third is the zero-based index of the most recent pad hit. It can be zero until
the first hit. Increment the counter after each hit. The remaining sixteen
values are source fractions for the pads in bank order, with −1 for idle pads
and for slots beyond the bank's size. A synthesized pad reports how far its
sound has decayed, from 0 at the strike to 1; a pad tab's lamp fades with it. The tap requires a history capacity of at
least 38 samples. The host ignores incomplete or malformed frames.

A `steps` graph can bind `playheads` to a step-positions stream (kind 6) for the arrays of the
[device data](device-data.md). It reports a complete frame of 258 finite values after each
leased block. The first is the number of voices `n` (0 to 16), the second the number of arrays
`m`, which must equal the number of declared `device_data` arrays. Then follow `m × n` step
indices, array by array in declaration order and voice by voice within an array: the zero-based
step the voice plays in that array, or −1 for an idle voice. Pad the rest with −1. A step must
be below the array's declared length. The tap requires a history capacity of at least 516
samples. Write the frame into fixed storage on the audio thread, without allocating.

A [device canvas](device-display.md) can name a live-values stream (kind 7) in its `live`
source. It reports a complete frame of 16 finite values after each leased block, one per channel
in the order the canvas names them, 0 for unused channels. The host keeps the last frame while
the device writes none, so a resting value stays drawn, and evaluates the display list's live
values from it on every frame without asking the device. A channel that counts events (a hammer
stroke) lets the canvas run an envelope from the moment the count changes. The tap requires a
history capacity of at least 32 samples.
