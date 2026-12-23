//! The shipped demo's arrangement, authentic device state and generated assets. The packaged
//! acceptance suite calls these checks on both host routes. The level render also runs against
//! the verified development fixtures.

use crate::common::BAR;
use std::path::PathBuf;
use std::sync::Arc;

use komponist_app::App;
use komponist_app::actions::{BitDepth, ExportRange};
use komponist_app::showcase::{bundled_demo, kessel, pick, pipe};
use komponist_model::automation::AutomationTarget;
use komponist_model::fixtures::demo_song;
use komponist_model::params::ParamId;
use komponist_model::{
    ClipContent, Device, DeviceId, DeviceRole, Project, Tap, Track, TrackOutput,
};
use komponist_plugin_contract::device_assets::AssetStatus;
use komponist_plugin_manager::{DeviceStatus, requires_bundled};
use komponist_session::device_host::{DeviceHost, PluginCatalogHost, PluginHost};

use crate::common::step_until;
use crate::export::{export, export_settings, peak_db, read, scratch};

const DEVICE_PREFIX: &str = "org.klang-studio.komponist.";

pub(super) fn assert_packaged_showcase(
    app: &mut App,
    project: &Project,
    factory: &PluginHost,
    repeat: &Project,
) {
    step_until(app, "all shipped demo devices ready", |app| {
        all_devices(project).all(|device| app.engine().host().verified_bundle(device.id).is_some())
    });
    let host = app.engine().host();
    check_device_catalog(project, host);
    check_factory_presets(project, host, factory);
    check_lead_wobble(project, host);
    check_keys_vibrato(project, host);
    check_song(project);
    check_kessel(project);
    check_routing(project);
    check_audio_tracks(project);
    check_generated_audio(project, repeat);
    check_warp(project);
    check_automation(project, host);
    check_surf(project, host);
    check_cello(project, host);
    check_pixel(project);
    check_sampler_assets(app, project);
}

fn device_id_is(device: &Device, slug: &str) -> bool {
    device.plugin.id.strip_prefix(DEVICE_PREFIX) == Some(slug)
}

fn authored_control(host: &dyn DeviceHost, device: DeviceId, name: &str) -> u32 {
    host.native_layout(device).unwrap().author_ids().unwrap()[name]
}

fn authored_target(host: &dyn DeviceHost, device: DeviceId, name: &str) -> AutomationTarget {
    AutomationTarget::Param {
        device,
        param: ParamId::plugin(authored_control(host, device, name)),
    }
}

fn all_devices(project: &Project) -> impl Iterator<Item = &Arc<Device>> {
    project
        .tracks
        .iter()
        .flat_map(|t| t.channel.devices.iter())
        .chain(project.master.devices.iter())
}

fn track_named<'a>(project: &'a Project, name: &str) -> &'a Track {
    project
        .tracks
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no track {name}"))
}

fn notes_of(project: &Project, track: usize) -> Vec<Vec<(i64, i64, u8, u8)>> {
    project.tracks[track]
        .clips
        .iter()
        .map(|c| match &c.content {
            ClipContent::Midi(m) => m.takes[m.active_take]
                .notes
                .iter()
                .map(|n| (n.start.0, n.length.0, n.pitch, n.velocity))
                .collect(),
            ClipContent::Step(_) | ClipContent::Audio(_) => Vec::new(),
        })
        .collect()
}

fn check_device_catalog(project: &Project, host: &dyn DeviceHost) {
    let mut count = 0;
    for device in all_devices(project) {
        count += 1;
        assert!(requires_bundled(&device.plugin), "{:?}", device.plugin);
        assert!(host.catalog().resolve(&device.plugin).is_some());
        assert!(host.bridge_pid(device.id).is_none());
        assert!(host.state_warning(device.id).is_none());
        assert!(device.state.is_some() || device_id_is(device, "sampler"));
    }
    // Drums 2, Bass 3, Lead 3, Pad 2, Keys 2, Arp 4, sampler demos 2, surf 1, Pixel 1, Forte and
    // Upright 2, Reverb bus 1, master 1, Kessel 1, Cello 1, Wind 3, Pipe 2, Pick 3.
    assert_eq!(
        count,
        2 + 3 + 3 + 2 + 2 + 4 + 2 + 1 + 1 + 2 + 1 + 1 + 1 + 1 + 3 + 2 + 3
    );
    // Packaging acceptance: the demo uses every shipped device.
    let slugs: std::collections::BTreeSet<_> = all_devices(project)
        .filter_map(|device| device.plugin.id.strip_prefix(DEVICE_PREFIX))
        .collect();
    assert_eq!(
        slugs.len(),
        19,
        "the demo must use every bundled device: {slugs:?}"
    );
    // The Arp's MIDI effects come first, the Limiter is on the master.
    let arp = &track_named(project, "Arp").channel.devices;
    let roles: Vec<_> = arp.iter().map(|d| d.role).collect();
    assert_eq!(
        roles,
        [
            DeviceRole::MidiEffect,
            DeviceRole::MidiEffect,
            DeviceRole::Instrument,
            DeviceRole::Effect
        ]
    );
    assert!(device_id_is(&project.master.devices[0], "limiter"));
    assert!(!track_named(project, "Arp").channel.mute);
}

fn check_factory_presets(project: &Project, host: &dyn DeviceHost, factory: &PluginHost) {
    for (track, presets) in [
        ("Drums", &[(1, "Tight Drums")][..]),
        ("Bass", &[(0, "Fat Saw"), (1, "Warm Bass"), (2, "Ducking")]),
        (
            "Lead",
            &[(0, "Saw Lead"), (1, "Low Cut 80 Hz"), (2, "Dotted Eighths")],
        ),
        ("Pad", &[(0, "Wide Pad"), (1, "Low Cut 80 Hz")]),
        ("Keys", &[(0, "E-Piano"), (1, "Soft Tape")]),
        (
            "Arp",
            &[
                (0, "A Minor Pentatonic"),
                (1, "Sixteenths Up/Down"),
                (2, "Dual Filter Pluck"),
                (3, "Eighth Ping-Pong"),
            ],
        ),
        ("Reverb", &[(0, "Large Hall")]),
        ("Vowel Pad", &[(0, "Vowel Pad")]),
        ("Tines", &[(0, "Velvet")]),
        ("Upright", &[(0, "Parlour")]),
        ("Tenor", &[(0, "Tenor Sax")]),
        ("Flute", &[(0, "Flute")]),
        ("Trumpet", &[(0, "Trumpet")]),
        ("Cello", &[(0, "Quartet Desk")]),
        (pick::TRACK, &[(0, pick::PRESET)]),
        (pick::FUNK, &[(0, pick::CLEAN)]),
        (pick::BASS, &[(0, pick::FINGER)]),
        ("Chip", &[(0, "Chip Chord")]),
        (pipe::TONEWHEEL_TRACK, &[(0, pipe::TONEWHEEL_PRESET)]),
        (pipe::PIPES_TRACK, &[(0, pipe::PIPES_PRESET)]),
        (kessel::TRACK, &[(0, kessel::PRESET)]),
    ] {
        for &(index, expected) in presets {
            let device = &track_named(project, track).channel.devices[index];
            let catalog = host.clap_presets(device);
            let (selected, _) = komponist_session::device_host::selected_preset(device, catalog)
                .unwrap_or_else(|| panic!("{track}: no preset for {}", device.plugin.id));
            assert!(catalog[selected].factory && catalog[selected].name == expected);
            let factory_state = factory
                .manager()
                .prepare_bundled_device(&device.plugin.id, Some(expected), &[], &[])
                .unwrap()
                .state
                .expect("factory preset state");
            // The synth volumes set the levels feeding the demo effects.
            // The Bass compressor is deliberately gentler for the demo's pre-fader kick, the Lead has a
            // mod-wheel wobble and the Keys a mod-wheel vibrato. The cello uses key switches
            // and an authored dynamics envelope. The tenor uses MIDI breath and growl,
            // and the trumpet plays polyphonic chords. Steel sets the chord window to
            // zero and Fret Bass enables hammer-ons.
            let edited = matches!(
                (track, expected),
                (pick::TRACK, pick::PRESET)
                    | (pick::BASS, pick::FINGER)
                    | ("Bass", "Ducking" | "Fat Saw")
                    | ("Pad", "Wide Pad")
                    | ("Vowel Pad", "Vowel Pad")
                    | ("Lead", "Saw Lead")
                    | ("Keys", "E-Piano")
                    | ("Tenor", "Tenor Sax")
                    | ("Trumpet", "Trumpet")
                    | ("Cello", "Quartet Desk")
                    | (pipe::TONEWHEEL_TRACK, pipe::TONEWHEEL_PRESET)
            );
            assert_eq!(
                device.state.as_ref() == Some(&factory_state),
                !edited,
                "{track}: {expected}"
            );
        }
    }
}

/// The Keys' matrix (#462): velocity on two operator levels from the preset, and LFO 2 on the
/// tuning through route 4 while the mod wheel is up. Its FM routing grid (#460) shows the
/// preset's three pairs, algorithm 5, with feedback on operator 6.
fn check_keys_vibrato(project: &Project, host: &dyn DeviceHost) {
    let hexa = &track_named(project, "Keys").channel.devices[0];
    let text = |name: &str| {
        let id = authored_control(host, hexa.id, name);
        host.param_value(hexa.id, id).unwrap().text.clone()
    };
    assert_eq!(
        ["mod1_src", "mod1_dst", "mod2_src", "mod2_dst"].map(text),
        ["Velocity", "Op 2 · Level", "Velocity", "Op 4 · Level"]
    );
    assert_eq!(
        ["mod4_dst", "mod4_src", "mod4_via", "lfo2_shape"].map(text),
        ["Tune", "LFO 2", "Mod Wheel", "Sine"]
    );
    assert_eq!(text("algorithm"), "5");
    let value = |name: &str| {
        let id = authored_control(host, hexa.id, name);
        host.param_value(hexa.id, id).unwrap().value
    };
    assert!(value("op2_to1") > 0.0 && value("op6_to5") > 0.0 && value("op6_feedback") > 0.0);
}

/// The Lead's LFO 2 moves the cutoff through route 4 while the mod wheel is up (#461), and its
/// distortion adds a little grit (#463).
fn check_lead_wobble(project: &Project, host: &dyn DeviceHost) {
    let hexa = &track_named(project, "Lead").channel.devices[0];
    let text = |name: &str| {
        let id = authored_control(host, hexa.id, name);
        host.param_value(hexa.id, id).unwrap().text.clone()
    };
    assert_eq!(
        ["mod4_dst", "mod4_src", "mod4_via", "lfo2_shape"].map(text),
        ["Filter · Cutoff", "LFO 2", "Mod Wheel", "Triangle"]
    );
    assert_eq!(text("mod4_amt"), "+13%");
    // Quarter notes at 124 BPM, on the log range 0.01 … 50 Hz.
    let rate = authored_control(host, hexa.id, "lfo2_rate");
    let position = host.param_value(hexa.id, rate).unwrap().value;
    let expected = (124.0_f64 / 60.0 / 0.01).ln() / (50.0_f64 / 0.01).ln();
    assert!((position - expected).abs() < 1e-4, "{position}");
    // A little grit from Hexa's own distortion, first in its chain, and the FX level taking the
    // louder lead back down (#463).
    assert_eq!(
        ["dist_type", "dist_mix", "dist_drive", "fx1_pos", "fx_level"].map(text),
        ["Soft", "25.0 %", "12.00 dB", "Pos. 1", "50.0 %"]
    );
}

fn check_song(showcase: &Project) {
    let fixture = demo_song();
    assert_eq!(showcase.name, fixture.name);
    assert_eq!(showcase.tempo, fixture.tempo);
    assert!(!showcase.loop_on);
    let bar = showcase.meter.ticks_per_bar();
    assert_eq!(
        showcase.loop_range,
        komponist_model::TickRange::new(
            komponist_model::Tick(8 * bar),
            komponist_model::Tick(12 * bar)
        ),
    );
    // Buses, audio tracks and the sampler demonstration are additions to the original song.
    let songs: Vec<&Arc<Track>> = showcase
        .tracks
        .iter()
        .filter(|t| {
            !t.is_bus()
                && !t.is_audio()
                && !matches!(
                    t.name.as_str(),
                    "Glass Pluck"
                        | "Glass Slices"
                        | komponist_app::showcase::surf::TRACK
                        | komponist_app::showcase::pixel::TRACK
                        | komponist_app::showcase::forte::TRACK
                        | komponist_app::showcase::forte::UPRIGHT_TRACK
                        | komponist_app::showcase::quartett::TRACK
                        | pick::TRACK
                        | pick::FUNK
                        | pick::BASS
                        | komponist_app::showcase::wind::TRACK
                        | komponist_app::showcase::wind::FLUTE
                        | komponist_app::showcase::wind::BRASS
                        | pipe::TONEWHEEL_TRACK
                        | pipe::PIPES_TRACK
                        | kessel::TRACK
                )
        })
        .collect();
    assert_eq!(songs.len(), fixture.tracks.len());
    assert_eq!(showcase.tracks.len(), fixture.tracks.len() + 21);
    for (i, (a, b)) in songs.iter().zip(&fixture.tracks).enumerate() {
        assert_eq!(
            (&a.name, a.hue, a.channel.pan),
            (&b.name, b.hue, b.channel.pan)
        );
        assert_eq!(a.clips.len(), b.clips.len(), "track {i}");
        for (ca, cb) in a.clips.iter().zip(&b.clips) {
            assert_eq!(
                (&ca.name, ca.start, ca.length),
                (&cb.name, cb.start, cb.length)
            );
        }
        if b.name != "Arp" {
            let notes = |p: &Project| {
                notes_of(
                    p,
                    p.tracks
                        .iter()
                        .position(|t| t.id == a.id || t.name == b.name)
                        .unwrap(),
                )
            };
            assert_eq!(notes(showcase), notes(&fixture), "track {i}");
        }
    }
    let drums = track_named(showcase, "Drums");
    let ClipContent::Step(beat_b) = &drums.clips[2].content else {
        panic!("Beat B must use the step sequencer");
    };
    let hats = &beat_b.rows[3].steps;
    assert!(hats[2].on && hats[10].on);
    assert_eq!((hats[2].probability, hats[10].probability), (75, 50));
    // Beat A keeps its played rows; the second adds a rim row with two quiet hits (#578).
    let rows = |clip: usize| {
        let ClipContent::Step(beat) = &drums.clips[clip].content else {
            panic!("Beat A must use the step sequencer");
        };
        beat.rows
            .iter()
            .map(|row| {
                let hits = row.steps.iter().filter(|step| step.on).count();
                (row.name.clone(), row.note, hits)
            })
            .collect::<Vec<_>>()
    };
    let played = [("Kick", 36, 4), ("Snare", 37, 2), ("Closed Hat", 39, 8)]
        .map(|(name, note, hits)| (name.to_owned(), note, hits));
    assert_eq!(rows(0), played);
    let mut fill = played.to_vec();
    fill.push(("Rim".to_owned(), 42, 2));
    assert_eq!(rows(1), fill);
    let ClipContent::Step(second) = &drums.clips[1].content else {
        unreachable!()
    };
    let rim = &second.rows[3].steps;
    assert_eq!(
        (rim[7].on, rim[7].velocity, rim[15].on, rim[15].velocity),
        (true, 52, true, 64)
    );
    // Unique ids across the project.
    let mut ids = Vec::new();
    for t in &showcase.tracks {
        ids.push(t.id.0);
        ids.extend(t.sends.iter().map(|s| s.id.0));
        ids.extend(t.channel.devices.iter().map(|d| d.id.0));
        for c in &t.clips {
            ids.push(c.id.0);
            if let ClipContent::Midi(m) = &c.content {
                ids.extend(m.takes[0].notes.iter().map(|n| n.id.0));
            }
        }
    }
    ids.extend(showcase.master.devices.iter().map(|d| d.id.0));
    ids.extend(
        showcase
            .master_automation
            .lanes
            .iter()
            .map(|lane| lane.id.0),
    );
    for track in &showcase.tracks {
        ids.extend(track.automation.lanes.iter().map(|lane| lane.id.0));
    }
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids are unique");
    assert!(ids.iter().all(|&i| i < showcase.next_id));
}

fn check_kessel(project: &Project) {
    use komponist_model::Tick;

    let kessel = track_named(project, kessel::TRACK);
    assert_eq!(
        kessel.output,
        TrackOutput::Bus(track_named(project, "Rhythm").id)
    );
    assert_eq!(kessel.channel.devices.len(), 1);
    assert!(device_id_is(&kessel.channel.devices[0], "kessel"));
    assert_eq!(kessel.clips.len(), 3);
    for (clip, (bar, bars)) in kessel.clips.iter().zip([(8, 2), (10, 2), (12, 4)]) {
        assert_eq!(
            (clip.start, clip.length),
            (Tick(bar * BAR), Tick(bars * BAR))
        );
        let ClipContent::Step(pattern) = &clip.content else {
            panic!("Kessel must play a step clip");
        };
        let row = |note| pattern.rows.iter().find(|row| row.note == note).unwrap();
        assert_eq!(pattern.length_steps, 32);
        assert!(row(49).steps[0].on, "crash on the downbeat");
        assert_eq!(
            row(39)
                .steps
                .iter()
                .enumerate()
                .filter_map(|(i, step)| step.on.then_some(i))
                .collect::<Vec<_>>(),
            [4, 12, 20, 28],
            "clap on the backbeat",
        );
        let hits = pattern.hits(clip.length);
        for (note, step, ratchet) in [(48, 29, 2), (45, 30, 3), (43, 31, 2)] {
            let from = Tick::from_steps(step);
            let until = Tick::from_steps(step + 1);
            let toms = hits
                .iter()
                .filter(|hit| hit.note == note && (from..until).contains(&hit.start));
            assert_eq!(toms.count(), if bar == 10 { ratchet } else { 0 });
        }
    }
}

fn check_routing(project: &Project) {
    let rhythm = track_named(project, "Rhythm");
    assert!(rhythm.is_bus() && rhythm.folder);
    assert_eq!(rhythm.output, TrackOutput::Master);
    let (drums, bass) = (track_named(project, "Drums"), track_named(project, "Bass"));
    assert_eq!(drums.output, TrackOutput::Bus(rhythm.id));
    assert_eq!(bass.output, TrackOutput::Bus(rhythm.id));
    let members = komponist_model::routing::group_members(project, rhythm.id);
    assert_eq!(
        members,
        [
            drums.id,
            bass.id,
            track_named(project, "Shaker").id,
            track_named(project, kessel::TRACK).id
        ]
    );

    let hall = track_named(project, "Reverb");
    assert!(hall.is_bus() && !hall.folder);
    assert_eq!(hall.channel.devices.len(), 1);
    assert!(device_id_is(&hall.channel.devices[0], "hall"));
    for name in ["Lead", "Pad"] {
        let track = track_named(project, name);
        let send = track
            .send_to(hall.id)
            .unwrap_or_else(|| panic!("{name} sends to Reverb"));
        assert!(send.enabled && send.tap == Tap::Post);
        assert!(
            (-12.0..=-8.0).contains(&send.level_db),
            "{name} {}",
            send.level_db
        );
        // The reverb moved to the bus: no Hall insert is left on the track.
        assert!(
            track
                .channel
                .devices
                .iter()
                .all(|d| !device_id_is(d, "hall"))
        );
    }
    // The Lead keeps its Delay as an insert.
    assert!(
        track_named(project, "Lead")
            .channel
            .devices
            .iter()
            .any(|d| device_id_is(d, "delay"))
    );

    // presse on the Bass is keyed by the Drums, pre-fader; the Drums' own presse has no sidechain.
    let keyed: Vec<_> = all_devices(project)
        .filter(|d| d.sidechain.is_some())
        .collect();
    assert_eq!(keyed.len(), 1);
    assert!(device_id_is(keyed[0], "presse"));
    assert!(bass.channel.devices.iter().any(|d| d.id == keyed[0].id));
    let sc = keyed[0].sidechain.unwrap();
    assert_eq!((sc.source, sc.tap), (drums.id, Tap::Pre));
    assert_eq!(komponist_model::routing::check(project), Ok(()));
}

fn check_audio_tracks(project: &Project) {
    use komponist_model::{AudioInput, ClipTimeMode, Hue, MonitorMode, Tick};
    assert_eq!(project.tempo.bpm, 124.0);
    let shaker = track_named(project, "Shaker");
    let sweep = track_named(project, "Sweep");
    assert_eq!(shaker.hue, Hue::TEAL);
    assert_eq!(sweep.hue, Hue::ORANGE);
    for track in [shaker, sweep] {
        assert!(track.is_audio());
        assert_eq!(track.channel.volume_db, -12.0);
        assert_eq!(track.audio.input, AudioInput::None);
        assert_eq!(track.audio.monitor, MonitorMode::Off);
        assert!(!track.arm);
    }
    assert_eq!(sweep.output, TrackOutput::Master);
    assert_eq!(shaker.clips.len(), 3);
    for (clip, (bar, bars, gain, fade_in, fade_out)) in shaker.clips.iter().zip([
        (0, 8, 0.0, 0, 0),
        (8, 4, -3.0, 0, BAR),
        (12, 4, -3.0, 1920, 0),
    ]) {
        assert_eq!(
            (clip.start, clip.length),
            (Tick(bar * BAR), Tick(bars * BAR))
        );
        let ClipContent::Audio(audio) = &clip.content else {
            panic!("audio clip");
        };
        assert_eq!(audio.time_mode, ClipTimeMode::RePitch);
        assert_eq!(audio.original_tempo.bpm, 120.0);
        assert_eq!(
            (audio.gain_db, audio.fade_in, audio.fade_out),
            (gain, Tick(fade_in), Tick(fade_out))
        );
        assert_eq!(audio.file.channels, 1);
    }
    let clip = &sweep.clips[0];
    assert_eq!((clip.start, clip.length), (Tick(6 * BAR), Tick(2 * BAR)));
    let ClipContent::Audio(audio) = &clip.content else {
        panic!("audio clip");
    };
    assert_eq!(audio.file.channels, 2);
    assert_eq!((audio.gain_db, audio.fade_in), (2.0, Tick(1920)));
    assert_eq!(audio.time_mode, ClipTimeMode::Fixed);
}

fn check_generated_audio(project: &Project, repeat: &Project) {
    for name in ["Shaker", "Sweep", "Pulse 90"] {
        let clip = &track_named(project, name).clips[0];
        let ClipContent::Audio(audio) = &clip.content else {
            panic!("audio clip");
        };
        let ClipContent::Audio(other) = &track_named(repeat, name).clips[0].content else {
            panic!("audio clip");
        };
        assert_ne!(audio.file.abs, other.file.abs);
        assert_eq!(
            std::fs::read(&audio.file.abs).unwrap(),
            std::fs::read(&other.file.abs).unwrap()
        );
        let wav = read(&audio.file.abs);
        assert_eq!(wav.spec.channels, audio.file.channels);
        assert_eq!(wav.spec.sample_rate, 48_000);
        assert_eq!(wav.spec.bits_per_sample, 24);
        assert_eq!(wav.frames, audio.file.frames);
        assert!(peak_db(&wav.samples) > -24.0, "{name} is audible");
        if wav.spec.channels == 2 {
            assert!(
                wav.samples.as_chunks::<2>().0.iter().any(|s| s[0] != s[1]),
                "stereo noise"
            );
        }
    }
}

fn check_sampler_assets(app: &mut App, project: &Project) {
    for (track, count) in [("Drums", 8), ("Glass Pluck", 1), ("Glass Slices", 1)] {
        let sampler = track_named(project, track).channel.instrument().unwrap().1;
        assert_eq!(sampler.asset_links.len(), count);
        assert!(
            sampler
                .asset_links
                .values()
                .all(|link| link.resolve(None).is_some())
        );
        step_until(app, &format!("{track}: linked samples ready"), |app| {
            app.engine()
                .host()
                .asset_slots(sampler.id)
                .is_some_and(|assets| {
                    assets.slots.len() == count
                        && assets
                            .slots
                            .iter()
                            .all(|slot| slot.status == AssetStatus::Ready)
                })
        });
    }

    let mut files = Vec::new();
    for (name, slice_mode) in [("Glass Pluck", false), ("Glass Slices", true)] {
        let track = track_named(project, name);
        let device = &track.channel.devices[0];
        assert!(device_id_is(device, "general-sampler"));
        let host = app.engine().host();
        let value = |name| host.param_base(device.id, authored_control(host, device.id, name));
        assert_eq!(value("root"), Some(48.0));
        assert_eq!(value("mode"), Some(if slice_mode { 2.0 } else { 1.0 }));
        assert_eq!(value("sync"), Some(f64::from(u8::from(!slice_mode))));
        // Smooth Random on the cutoff (#365).
        assert_eq!(value("lfo_shape"), Some(6.0));
        assert_eq!(value("lfo_target"), Some(2.0));
        app.engine_mut()
            .host_mut()
            .request_waveform_markers(device.id, 0);
        step_until(app, &format!("{name}: live markers ready"), |app| {
            app.engine()
                .host()
                .waveform_markers(device.id, 0)
                .is_some_and(|markers| {
                    if slice_mode {
                        markers.editable
                    } else {
                        markers.default_options.is_some()
                    }
                })
        });
        let markers = app.engine().host().waveform_markers(device.id, 0).unwrap();
        let expected: &[f64] = if slice_mode {
            &[0.75, 1.5, 2.5, 3.0, 3.5]
        } else {
            &[]
        };
        assert_eq!(markers.positions, expected);
        files.push(device.asset_links[&0].resolve(None).unwrap());
        let ClipContent::Midi(midi) = &track.clips[0].content else {
            panic!("the sampler is played from MIDI");
        };
        assert_eq!(midi.takes[0].notes.len(), 4);
    }
    assert_eq!(files[0], files[1]);
    let wav = read(&files[0]);
    assert_eq!(wav.spec.channels, 1);
    assert_eq!(wav.spec.sample_rate, 48_000);
    assert_eq!(wav.frames, 4 * 48_000);
    assert!(peak_db(&wav.samples) > -12.0);
}

#[test]
fn headless_loads_a_shipped_device_from_the_verified_fixture_inventory() {
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    let Some(hexa) = host.catalog().entries().iter().find(|entry| {
        entry.plugin.id == "org.klang-studio.komponist.hexa" && requires_bundled(&entry.plugin)
    }) else {
        assert!(
            !std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_some_and(|value| value == "1"),
            "verified headless fixtures are missing"
        );
        return;
    };
    let (project, _, device) = crate::common::instrument_project("Headless", hexa.plugin.clone());
    let mut app = App::headless(project);
    step_until(&mut app, "verified headless Hexa", |app| {
        app.engine().host().status(device) == DeviceStatus::Ok
    });
    let host = app.engine().host();
    assert!(host.verified_bundle(device).is_some());
    assert!(host.native_layout(device).is_some());
    assert!(host.bridge_pid(device).is_none());
}

/// The Arp clip comes from a bundled MIDI file (#743): one chord per bar over the clip's length.
#[test]
fn the_fixture_demo_reads_the_arp_chords_from_a_midi_file() {
    let host = PluginHost::headless_fixture();
    if host.catalog().entries().is_empty() {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"),
            "the fixture catalog is empty"
        );
        eprintln!("skipping: build the bundles with scripts/build-test-plugins.sh");
        return;
    }
    let project = bundled_demo(&host, &scratch("arp-demo").join("kit")).unwrap();
    let arp = project.tracks.iter().find(|t| t.name == "Arp").unwrap();
    let ClipContent::Midi(midi) = &arp.clips[0].content else {
        panic!("the Arp clip is MIDI");
    };
    let bars: Vec<Vec<u8>> = midi
        .active()
        .notes
        .chunks(3)
        .enumerate()
        .map(|(bar, chord)| {
            assert!(
                chord
                    .iter()
                    .all(|n| n.start.0 == bar as i64 * BAR && n.length.0 == BAR)
            );
            chord.iter().map(|n| n.pitch).collect()
        })
        .collect();
    let (c, a, f, g) = ([60, 64, 67], [57, 60, 64], [57, 60, 65], [55, 59, 62]);
    assert_eq!(bars, [c, c, a, f, c, c, a, g]);
}

/// The demo built from the verified development fixtures has Pixel's countermelody (the packaged
/// acceptance suite checks the rest against the release payload).
#[test]
fn the_fixture_demo_has_the_chip_countermelody() {
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    if !host
        .catalog()
        .entries()
        .iter()
        .any(|entry| entry.plugin.id == format!("{DEVICE_PREFIX}pixel"))
    {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"),
            "Pixel is missing from the fixture catalog"
        );
        eprintln!("skipping: build the bundles with scripts/build-test-plugins.sh");
        return;
    }
    let project = bundled_demo(&host, &scratch("chip-demo").join("kit")).unwrap();
    check_pixel(&project);
}

#[test]
fn the_demo_shows_both_pipe_organs_and_changes_rotor_speed_at_the_chorus() {
    use komponist_model::Tick;
    use komponist_model::automation::Shape;

    let host = PluginHost::headless_fixture();
    if host.catalog().entries().is_empty() {
        assert!(std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"));
        return;
    }
    let project = bundled_demo(&host, &scratch("pipe-demo")).unwrap();
    let tonewheel = track_named(&project, pipe::TONEWHEEL_TRACK);
    let chapel = track_named(&project, pipe::PIPES_TRACK);
    for track in [tonewheel, chapel] {
        assert!(device_id_is(&track.channel.devices[0], "pipe"));
        assert!(track.clips.iter().all(|clip| matches!(&clip.content,
            ClipContent::Midi(midi) if !midi.active().notes.is_empty())));
    }
    assert_eq!(tonewheel.clips.len(), 2);
    assert_eq!(tonewheel.clips[0].start, Tick(6 * BAR));
    assert_eq!(tonewheel.clips[1].start, Tick(8 * BAR));
    assert_eq!(chapel.clips.len(), 1);
    assert_eq!(chapel.clips[0].start, Tick(10 * BAR));

    let device = &tonewheel.channel.devices[0];
    let targets = host
        .manager()
        .prepare_bundled_device(
            &device.plugin.id,
            Some(pipe::TONEWHEEL_PRESET),
            &[],
            &["rotor_speed", "expression"],
        )
        .unwrap()
        .targets;
    let lane = |key| {
        tonewheel
            .automation
            .lane(&AutomationTarget::Param {
                device: device.id,
                param: targets[key].0.clone(),
            })
            .unwrap()
    };
    let rotor = lane("rotor_speed").points.as_slice();
    assert_eq!(
        rotor
            .iter()
            .map(|p| (p.tick, p.value, p.shape))
            .collect::<Vec<_>>(),
        [
            (Tick(6 * BAR), 0.5, Shape::Hold),
            (Tick(8 * BAR), 1.0, Shape::Hold),
            (Tick(10 * BAR), 0.5, Shape::Hold),
        ]
    );
    let expression = lane("expression").points.as_slice();
    assert!(expression[0].value < expression[2].value);
    assert_eq!(expression[2].tick, tonewheel.clips[1].start);
}

#[test]
fn the_demo_cello_switches_to_a_bowed_swell_with_portamento() {
    let host = PluginHost::headless_fixture();
    if host.catalog().entries().is_empty() {
        assert!(std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"));
        return;
    }
    let project = bundled_demo(&host, &scratch("cello-demo")).unwrap();
    let device = track_named(&project, "Cello").channel.devices[0].id;
    let mut app = App::headless(project.clone());
    step_until(&mut app, "cello switches", |app| {
        let host = app.engine().host();
        host.native_layout(device).is_some() && host.note_names(device).len() == 7
    });
    check_cello(&project, app.engine().host());
}

fn check_cello(project: &Project, host: &dyn DeviceHost) {
    use komponist_model::automation::effective_value_at;

    let track = track_named(project, "Cello");
    let device = &track.channel.devices[0];
    assert!(device_id_is(device, "quartett"));
    let clip = &track.clips[0];
    let ClipContent::Midi(midi) = &clip.content else {
        unreachable!()
    };
    let [pizz, plucks @ .., endless, a, e, g] = midi.active().notes.as_slice() else {
        panic!("expected pizzicato and endless phrases")
    };
    assert_eq!((pizz.pitch, endless.pitch), (15, 18));
    assert!(!plucks.is_empty());
    assert!(
        plucks
            .iter()
            .all(|n| n.pitch > 18 && pizz.start < n.start && n.start + n.length <= endless.start)
    );
    assert!(endless.start < a.start);
    assert_eq!((a.pitch, e.pitch, g.pitch), (57, 52, 55));
    assert!(a.start + a.length > e.start && e.start + e.length > g.start);
    let value = |name| {
        host.param_value(device.id, authored_control(host, device.id, name))
            .unwrap()
            .value
    };
    let threshold = value("portamento_threshold");
    assert!(f64::from(e.velocity) >= threshold && f64::from(g.velocity) < threshold);
    assert!(value("portamento_time") > 0.);
    assert_eq!(value("auto_dynamics"), 0.);
    let target = authored_target(host, device.id, "dynamics");
    let at = |tick| effective_value_at(track, &target, clip.start + tick).unwrap();
    assert!(at(a.start) < at(e.start) && at(e.start) < at(g.start));
    assert!(at(g.start) - at(g.start + g.length) > 0.25);
    assert_eq!(value("players"), 1.);
    assert_eq!(value("key_switches"), 1.);
    for entry in host.note_names(device.id) {
        assert_eq!(
            entry.kind,
            komponist_plugin_contract::note_names::NoteKind::KeySwitch
        );
    }
}

#[test]
fn the_fixture_demo_opens_kessel_digital_on_track_selection() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable as _;
    use komponist_app::actions::{SelectMode, SelectionChange};
    use komponist_app::ui_state::DockTab;
    use komponist_app::{Action, UiAction};
    use komponist_i18n::Lang;
    use komponist_session::device_host::selected_preset;

    let host = PluginHost::headless_fixture();
    if host.catalog().entries().is_empty() {
        assert!(std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"));
        return;
    }
    let project = bundled_demo(&host, &scratch("kessel-demo")).unwrap();
    check_kessel(&project);
    check_routing(&project);
    check_song(&project);
    let kessel = track_named(&project, kessel::TRACK);
    let track = kessel.id;
    let device = &kessel.channel.devices[0];

    for lang in [Lang::De, Lang::En] {
        let mut app = App::headless(project.clone()).with_lang(lang);
        step_until(&mut app, "Kessel's verified native layout", |app| {
            let host = app.engine().host();
            host.status(device.id) == DeviceStatus::Ok && host.native_layout(device.id).is_some()
        });
        let presets = app.engine().host().clap_presets(device);
        let (index, _) = selected_preset(device, presets).expect("Digital preset selected");
        assert!(presets[index].factory && presets[index].name == kessel::PRESET);

        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![track],
            mode: SelectMode::Replace,
        })));
        app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
        let harness = crate::common::ui::harness(app);
        harness.get_by_role_and_label(Role::RadioGroup, lang.devices_pages());
        harness.get_by_role_and_label(Role::RadioButton, lang.page_kessel_kick());
    }
}

/// The Lead of the demo built from the verified development fixtures has the mod-wheel wobble and
/// the grit of its distortion.
#[test]
fn the_fixture_demo_lead_moves_the_cutoff_with_the_mod_wheel() {
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    if !host
        .catalog()
        .entries()
        .iter()
        .any(|entry| entry.plugin.id == format!("{DEVICE_PREFIX}hexa"))
    {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"),
            "Hexa is missing from the fixture catalog"
        );
        eprintln!("skipping: build the bundles with scripts/build-test-plugins.sh");
        return;
    }
    let mut project = bundled_demo(&host, &scratch("lead-demo").join("kit")).unwrap();
    project.tracks.retain(|track| track.name == "Lead");
    let lead = track_named(&project, "Lead").channel.devices[0].id;
    let mut app = App::headless(project.clone());
    step_until(&mut app, "the Lead's Hexa", |app| {
        let host = app.engine().host();
        host.status(lead) == DeviceStatus::Ok && host.native_layout(lead).is_some()
    });
    check_lead_wobble(&project, app.engine().host());
}

/// Levels of the demo: renders every track alone and the master with and without the Limiter,
/// offline (no audio device). `SHOWCASE_RENDER_DIR` names the folder for the WAV files.
/// `cargo test -p komponist-app --test it showcase::render_levels -- --ignored --nocapture`
/// The test uses the locally built verified fixtures, or the verified package named by
/// `KOMPONIST_CURRENT_BUNDLED_APP`.
#[test]
#[ignore = "slow analysis, run by hand"]
fn render_levels() {
    let out: PathBuf = std::env::var_os("SHOWCASE_RENDER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| scratch("levels"));
    std::fs::create_dir_all(&out).unwrap();
    let launcher = std::env::var_os("KOMPONIST_CURRENT_BUNDLED_APP").map(PathBuf::from);
    let host = || {
        if let Some(launcher) = &launcher {
            super::bundled_current::scan(launcher, &out)
        } else {
            komponist_session::device_host::PluginHost::headless_fixture()
        }
    };
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    let measure = |project: Project, name: &str, depth: BitDepth| {
        let dir = scratch(name);
        let mut app = crate::common::app_with(project, host());
        crate::common::step_until(&mut app, "demo plugins", |app| {
            all_devices(app.project()).all(|device| {
                let host = app.engine().host();
                host.status(device.id) == DeviceStatus::Ok
                    && host.verified_bundle(device.id).is_some()
                    && host.state_warning(device.id).is_none()
            })
        });
        app.step();
        let mut settings = export_settings(&dir, ExportRange::Song);
        settings.normalize = false;
        settings.bit_depth = depth;
        settings.folder = out.clone();
        settings.file_name = format!("{name}.wav");
        export(&mut app, settings);
        let wav = read(&out.join(format!("{name}.wav")));
        let rms =
            (wav.samples.iter().map(|x| x * x).sum::<f32>() / wav.samples.len() as f32).sqrt();
        // The first low E must sustain after the pick transient, before the
        // next chord. A loud strum later in the clip cannot mask a lost onset.
        if name == "track-steel" {
            let body = &wav.samples[2 * 4800..2 * 16_800];
            let level = peak_db(body);
            println!("Steel opening E2 (100–350 ms): {level:.1} dBFS");
            assert!(level > -48., "missing opening low E");
        }
        // The loudest second (stereo interleaved at 48 kHz).
        let loudest = wav
            .samples
            .chunks(2 * 48_000)
            .filter(|c| c.len() == 2 * 48_000)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .fold(0.0_f32, f32::max);
        println!(
            "{name:>12}: peak {:6.1} dBFS  rms {:6.1} dBFS  loudest 1 s rms {:6.1} dBFS",
            peak_db(&wav.samples),
            db(rms),
            db(loudest)
        );
        assert!(rms > 1e-6, "{name} is silent");
        peak_db(&wav.samples)
    };
    let kit = out.join("kit");
    let base = bundled_demo(&host(), &kit).unwrap();
    // Each track alone with its routing (the buses stay, they are silent without input), so the
    // level of Lead and Pad includes their Hall send. A sidechain whose source is gone is cleared.
    for keep in base.tracks.iter().filter(|t| !t.is_bus()) {
        let mut p = base.clone();
        p.tracks.retain(|t| t.is_bus() || t.id == keep.id);
        let ids: Vec<_> = p.tracks.iter().map(|t| t.id).collect();
        for t in &mut p.tracks {
            for d in &mut Arc::make_mut(t).channel.devices {
                if d.sidechain.is_some_and(|sc| !ids.contains(&sc.source)) {
                    Arc::make_mut(d).sidechain = None;
                }
            }
        }
        Arc::make_mut(&mut p.master).devices.clear();
        let name = format!("track-{}", keep.name.to_lowercase());
        measure(p, &name, BitDepth::Float32);
    }
    // The Bass keyed by the Drums, whose fader is pulled down (the tap is pre-fader): the Bass as
    // it sits in the mix, ducked by the kick, without the kick itself.
    let mut keyed = base.clone();
    let drums = track_named(&keyed, "Drums").id;
    keyed
        .tracks
        .retain(|t| t.is_bus() || t.name == "Bass" || t.id == drums);
    for t in &mut keyed.tracks {
        if t.id == drums {
            Arc::make_mut(t).channel.volume_db = -90.0;
        }
    }
    Arc::make_mut(&mut keyed.master).devices.clear();
    measure(keyed, "track-bass-keyed", BitDepth::Float32);
    let mut no_limiter = base.clone();
    Arc::make_mut(&mut no_limiter.master).devices.clear();
    let input_peak = measure(no_limiter, "master-no-limiter", BitDepth::Float32);
    let master_peak = measure(base, "night-drive", BitDepth::Int24);
    assert!(master_peak <= -0.29, "master peak {master_peak} dBFS");
    // The master's Limiter has 3 dB of input gain; keep its peak reduction around 2 dB or less.
    let reduction = input_peak + 3.0 - master_peak;
    assert!(reduction <= 2.0, "limiter peak reduction {reduction} dB");
}

fn check_warp(project: &Project) {
    let pulse = track_named(project, "Pulse 90");
    let c = &pulse.clips[0];
    let ClipContent::Audio(a) = &c.content else {
        panic!("audio")
    };
    assert_eq!(project.tempo.bpm, 124.0);
    assert_eq!(
        (c.start, c.length),
        (
            komponist_model::Tick(4 * BAR),
            komponist_model::Tick(2 * BAR)
        )
    );
    assert!(a.warp_enabled());
    assert_eq!(a.original_tempo.bpm, 90.0);
    assert_eq!(
        (a.file.frames, a.file.sample_rate, a.file.channels),
        (256000, 48000, 2)
    );
    assert_eq!(a.source_frames(c.length, project.tempo), 256000);
    // #454: the same loop unfitted, as an import leaves it: Fixed at the project tempo, muted, so
    // the editor suggests the detected 90 BPM without changing the mix.
    let raw = &pulse.clips[1];
    let ClipContent::Audio(r) = &raw.content else {
        panic!("audio")
    };
    assert_eq!(raw.name, "Pulse 90 Raw");
    assert_eq!(
        (raw.start, raw.length),
        (
            komponist_model::Tick(12 * BAR),
            komponist_model::Tick(2 * BAR)
        )
    );
    assert!(raw.mute);
    assert!(!r.warp_enabled());
    assert_eq!(r.time_mode, komponist_model::ClipTimeMode::Fixed);
    assert_eq!(r.original_tempo, project.tempo);
    assert_eq!(r.file.abs, a.file.abs);
}

fn check_automation(project: &Project, host: &dyn DeviceHost) {
    use komponist_model::Tick;
    use komponist_model::automation::effective_value_at;

    let lead = track_named(project, "Lead");
    let pad = track_named(project, "Pad");
    let cutoff = authored_target(host, pad.channel.devices[0].id, "cutoff");
    let feedback = authored_target(host, lead.channel.devices[0].id, "feedback");
    let delay = lead.channel.devices.last().unwrap().id;
    assert_eq!(
        lead.macros.0[0].mappings[0].target,
        authored_target(host, delay, "mix")
    );
    let clip = lead
        .clips
        .iter()
        .find(|clip| clip.name == "Lead B")
        .unwrap();
    let loop_length = clip.loop_length.expect("Lead B has two repetitions");
    assert!(lead.automation.shown);
    assert!(lead.automation.lane(&feedback).is_some());
    assert_eq!(clip.automation[0].target, feedback);
    let points = clip.automation[0].points.as_slice();
    assert!(points[1].value - points[0].value >= 0.15);
    assert_eq!(
        effective_value_at(lead, &feedback, clip.start + Tick(480)),
        effective_value_at(lead, &feedback, clip.start + loop_length + Tick(480))
    );
    let cutoff_points = pad.automation.lane(&cutoff).unwrap().points.as_slice();
    assert!(cutoff_points[0].value < cutoff_points[1].value);
    let macro_target = AutomationTarget::Macro { index: 0 };
    let macro_lane = pad.automation.lane(&macro_target).unwrap();
    assert!(macro_lane.points.as_slice()[0].value > macro_lane.points.as_slice()[1].value);
    assert!(
        clip.automation
            .iter()
            .any(|envelope| envelope.target == macro_target)
    );
    assert_eq!(
        effective_value_at(lead, &macro_target, clip.start),
        Some(0.25)
    );
    assert_eq!(
        effective_value_at(pad, &macro_target, Tick::ZERO),
        Some(1.0)
    );
    let keys = track_named(project, "Keys");
    assert!(keys.automation.lane(&AutomationTarget::Volume).is_some());
    let master = project
        .master_automation
        .lane(&AutomationTarget::Volume)
        .unwrap();
    assert_eq!(master.points.as_slice().last().unwrap().value, 0.0);
    assert!(
        project
            .tracks
            .iter()
            .flat_map(|t| t.automation.lanes.iter())
            .chain(project.master_automation.lanes.iter())
            .flat_map(|lane| lane.points.as_slice())
            .all(|point| (0.0..=1.0).contains(&point.value))
    );
}

fn check_surf(project: &Project, host: &dyn DeviceHost) {
    use komponist_model::Tick;
    use komponist_model::automation::effective_value_at;

    let track = track_named(project, komponist_app::showcase::surf::TRACK);
    let device = &track.channel.devices[0];
    assert!(device_id_is(device, "surf"));
    let index = project
        .tracks
        .iter()
        .position(|t| t.id == track.id)
        .unwrap();
    let notes = notes_of(project, index);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].len(), 8);
    let target = authored_target(host, device.id, "osc_b_pos");
    let at = |bar: i64| effective_value_at(track, &target, Tick::from_steps(bar * 16)).unwrap();
    assert!(at(8) < 0.2 && at(16) > 0.8 && at(12) > at(9));
    // Position A runs through the whole table and back.
    let a = authored_target(host, device.id, "osc_a_pos");
    let at = |bar: i64| effective_value_at(track, &a, Tick::from_steps(bar * 16)).unwrap();
    assert_eq!((at(8), at(12)), (0.0, 1.0));
    assert!(at(10) > 0.2 && at(10) < 0.8 && at(16) < 0.5);
}

/// Pixel's track (#421): a countermelody of held octaves in the second half, so the chip
/// arpeggio alternates the two notes of each.
fn check_pixel(project: &Project) {
    let track = track_named(project, komponist_app::showcase::pixel::TRACK);
    assert!(device_id_is(&track.channel.devices[0], "pixel"));
    assert_eq!(track.channel.devices.len(), 1);
    let clip = &track.clips[0];
    assert_eq!(clip.start, komponist_model::Tick(8 * BAR));
    let index = project
        .tracks
        .iter()
        .position(|t| t.id == track.id)
        .unwrap();
    let notes = &notes_of(project, index)[0];
    assert_eq!(notes.len(), 36);
    // Each note sounds with its octave below (the clip keeps them sorted by start and pitch).
    for pair in notes.chunks(2) {
        let [(start, length, low, _), (high_start, high_length, high, _)] = pair else {
            unreachable!("pairs");
        };
        assert_eq!((start, length, *low + 12), (high_start, high_length, *high));
    }
    // Every upper note is in A minor pentatonic.
    assert!(
        notes
            .iter()
            .all(|(_, _, pitch, _)| [0, 2, 4, 7, 9].contains(&(pitch % 12)))
    );
}

// The four approved overview windows, using the shipped demo and the normal UI actions.
#[test]
fn the_demo_matches_the_new_look_overview() {
    use egui::{Role, vec2};
    use egui_kittest::SnapshotResults;
    use egui_kittest::kittest::Queryable as _;
    use komponist_app::actions::{SelectMode, SelectionChange};
    use komponist_app::ui_state::{DockTab, SidebarArea};
    use komponist_app::{Action, TransportAction, UiAction};
    use komponist_i18n::Lang;

    #[derive(Clone, Copy)]
    enum Window {
        PianoRoll,
        Mixer,
        CompactMixer,
        Devices,
    }

    let host = PluginHost::headless_fixture();
    if host.catalog().entries().is_empty() {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"),
            "build the verified test plugins before running the overview snapshots",
        );
        return;
    }
    let project = bundled_demo(&host, &scratch("new-look-overview")).unwrap();
    // Keep decoded waveform data alive across the eight views so no arrangement snapshot
    // captures the asynchronous pending state.
    let _audio_files: Vec<_> = project
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter_map(|clip| {
            let ClipContent::Audio(audio) = &clip.content else {
                return None;
            };
            let file = komponist_audiofile::FilePool::global()
                .open(&audio.file.abs)
                .unwrap();
            file.peaks().unwrap();
            Some(file)
        })
        .collect();
    let lead = track_named(&project, "Lead");
    let lead_a = lead
        .clips
        .iter()
        .find(|clip| clip.name == "Lead A")
        .unwrap();
    let ClipContent::Midi(midi) = &lead_a.content else {
        panic!("Lead A is a MIDI clip");
    };
    let notes: Vec<_> = midi
        .active()
        .notes
        .iter()
        .skip(2)
        .take(2)
        .map(|note| note.id)
        .collect();
    assert_eq!(notes.len(), 2);

    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (window, name, size) in [
            (Window::PianoRoll, "piano-roll", vec2(1600.0, 1000.0)),
            (Window::Mixer, "mixer", vec2(1600.0, 1000.0)),
            (Window::CompactMixer, "compact-mixer", vec2(1600.0, 1000.0)),
            (Window::Devices, "smallest", vec2(1024.0, 700.0)),
        ] {
            let mut app = App::headless(project.clone()).with_lang(lang);
            step_until(&mut app, "all overview devices ready", |app| {
                all_devices(app.project()).all(|device| {
                    let host = app.engine().host();
                    host.verified_bundle(device.id).is_some()
                        && host.status(device.id) == DeviceStatus::Ok
                })
            });
            let mut harness = crate::common::ui::harness_size(app, size, 1.0);
            harness.run_steps(3);
            let app = harness.state_mut();
            app.dispatch(Action::Transport(TransportAction::Locate(
                lead_a.start + komponist_model::Tick(BAR + komponist_model::PPQ + 120),
            )));
            match window {
                Window::PianoRoll => {
                    app.dispatch(Action::Ui(UiAction::OpenInspector));
                    app.dispatch(Action::Ui(UiAction::OpenClip(lead_a.id)));
                    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Notes {
                        notes: notes.clone(),
                        mode: SelectMode::Replace,
                    })));
                }
                Window::Mixer => {
                    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
                        tracks: vec![lead.id],
                        mode: SelectMode::Replace,
                    })));
                    app.dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Browser)));
                    app.dispatch(Action::Ui(UiAction::ToggleMixer));
                }
                Window::CompactMixer => {
                    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
                        tracks: vec![lead.id],
                        mode: SelectMode::Replace,
                    })));
                    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Mixer)));
                    app.dispatch(Action::Ui(UiAction::OpenInspector));
                }
                Window::Devices => {
                    app.ui_mut().track_macros.collapsed.insert(lead.id, false);
                    app.dispatch(Action::Ui(UiAction::OpenClip(lead_a.id)));
                    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
                    if app.ui().layout.dock_maximized {
                        app.dispatch(Action::Ui(UiAction::ToggleDockMaximized));
                    }
                    app.dispatch(Action::Ui(UiAction::OpenInspector));
                }
            }
            harness.run_steps(6);
            if matches!(window, Window::PianoRoll) {
                harness.get_by_label(&lang.status_notes_selected(&lead_a.name, notes.len()));
            }
            if let Some(cpu) = harness.query_by_role_and_label(Role::Status, lang.transport_cpu()) {
                let rect = cpu.rect();
                harness.mask(rect.expand(2.0));
            }
            let snapshot = format!("overview-demo-{name}{suffix}-1x");
            harness.snapshot(snapshot);
            results.extend_harness(&mut harness);
        }
    }
    results.unwrap();
}
