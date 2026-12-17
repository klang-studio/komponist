//! Soak test (WP-61): random edits, transport moves, recordings, MIDI input and exports while the
//! demo plays on the null backend (48 kHz, 256 frames, real time), with the whole UI drawn every
//! frame. The audio callback runs inside `assert_no_alloc` (debug builds abort on an allocation
//! or free in it, the export render included).
//!
//! Checked at the end:
//! - no callback whose own work took longer than its period (`StreamStats::overruns`: an xrun the
//!   app caused); asserted in release builds, where the timing means something, and reported in
//!   debug builds (unoptimised hexa),
//! - the audio thread kept running: at least 90 % of the callbacks the elapsed time asks for in
//!   release builds, 75 % in debug builds (a lock or a stall on the audio thread would show here;
//!   `KOMPONIST_SOAK_MIN_CALLBACKS` overrides the percentage, see below),
//! - the engine applied every command (none waiting at the end).
//!
//! `cargo test` runs a few seconds. The long version is opt-in:
//!
//! ```text
//! KOMPONIST_SOAK_SECS=1800 cargo test --release -p komponist-app --test soak -- --nocapture
//! ```
//!
//! `KOMPONIST_SOAK_SEED` replays a run (the seed is printed). The engine runs with the app's
//! default worker threads (WP-65: automatic, 4 on a 6-core machine); `KOMPONIST_SOAK_WORKERS`
//! sets another count (0 = single-threaded).
//!
//! `KOMPONIST_SOAK_MIN_CALLBACKS` (percent) replaces the callback minimum. Only for machines whose
//! scheduler, not the app, decides it: the null backend's timer thread runs at normal priority,
//! and on a small shared CI VM (macOS runner: 3 vCPUs) it wakes late and drops callbacks (seen:
//! 65–73 % of them, with a peak load of 70–93 % and 0–1 overruns, #94). The macOS CI job sets
//! it; a deadlock or a stall of the audio thread still fails there.

mod common;

use std::time::{Duration, Instant};

use egui::{Context, RawInput, Rect, pos2, vec2};
use komponist_app::actions::{ExportRange, PluginAction};
use komponist_app::{Action, App, EditAction, ProjectAction, TransportAction, UiAction};
use komponist_audio::{MidiPortId, TestMidiSource};
use komponist_engine::TransportState;
use komponist_model::edits::{
    ChannelProp, NewClip, NewClipContent, NewNote, ProjectProp, TrackProp,
};
use komponist_model::fixtures::demo_project;
use komponist_model::{
    ClipContent, ClipId, DeviceRole, NoteId, PluginRef, Project, Tempo, Tick, TickRange, TrackId,
};
use std::sync::Arc;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const BAR: i64 = komponist_model::Meter::FOUR_FOUR.ticks_per_bar();
/// Default length of the run inside `cargo test`.
const SHORT: Duration = Duration::from_secs(6);
/// UI frame cadence (60 fps).
const FRAME: Duration = Duration::from_micros(16_667);
/// The null backend's period: 256 frames at 48 kHz.
const PERIOD: Duration = Duration::from_micros(5_333);
/// The generator keeps the project around the demo's size, so the load stays that of a session
/// (unbounded growth would only measure hexa with 100 tracks).
const MAX_TRACKS: usize = 10;
const MAX_CLIPS: usize = 40;
const MAX_NOTES_PER_CLIP: usize = 200;
const HEXA: &str = "org.klang-studio.komponist.hexa";

/// Choose from the first eight advertised presets to keep the soak's preset variation bounded.
fn preset_source(
    rng: &mut Rng,
    presets: &[komponist_plugin_contract::clap_presets::ClapPreset],
) -> Option<komponist_plugin_contract::clap_presets::ClapPresetSource> {
    let presets = &presets[..presets.len().min(8)];
    if presets.is_empty() {
        return None;
    }
    Some(presets[rng.below(presets.len())].source.clone())
}

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len())])
    }
}

/// The demo with one shipped Hexa per MIDI instrument track and without external effects.
fn soak_project(hexa: &PluginRef) -> Project {
    let mut p = demo_project();
    for track in &mut p.tracks {
        let track = Arc::make_mut(track);
        track
            .channel
            .devices
            .retain(|device| device.role == DeviceRole::Instrument);
        for device in &mut track.channel.devices {
            let device = Arc::make_mut(device);
            device.plugin = hexa.clone();
            device.state = None;
        }
    }
    Arc::make_mut(&mut p.master).devices.clear();
    p
}

fn input(t: f64) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1080.0))),
        time: Some(t),
        ..Default::default()
    }
}

fn tracks(app: &App) -> Vec<TrackId> {
    app.project().tracks.iter().map(|t| t.id).collect()
}

/// The MIDI clips with their notes.
fn midi_clips(app: &App) -> Vec<(ClipId, Vec<NoteId>)> {
    app.project()
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .filter_map(|c| match &c.content {
            ClipContent::Midi(m) => Some((c.id, m.active().notes.iter().map(|n| n.id).collect())),
            ClipContent::Step(_) | ClipContent::Audio(_) => None,
        })
        .collect()
}

/// Up to `max` random notes.
fn random_notes(rng: &mut Rng, max: usize) -> Vec<NewNote> {
    let n = rng.below(max + 1);
    (0..n)
        .map(|_| NewNote {
            start: Tick(rng.below(16) as i64 * BAR / 4),
            length: Tick(60 + rng.below(4 * BAR as usize) as i64),
            pitch: 36 + rng.below(48) as u8,
            velocity: 1 + rng.below(127) as u8,
        })
        .collect()
}

/// One random user action (or MIDI input), applied to `app`.
/// Returns what it did (for the overrun diagnostics).
fn act(
    app: &mut App,
    rng: &mut Rng,
    midi: &TestMidiSource,
    held: &mut Vec<u8>,
    export: &mut u32,
) -> Option<String> {
    let track = rng.pick(&tracks(app));
    let clips = midi_clips(app);
    let clip = rng
        .pick(&(0..clips.len()).collect::<Vec<_>>())
        .map(|i| &clips[i]);
    let action = match rng.below(100) {
        // Transport.
        0..=5 => Action::Transport(TransportAction::Locate(Tick(rng.below(8) as i64 * BAR / 2))),
        6 => Action::Transport(TransportAction::ToggleLoop),
        7 => Action::Transport(TransportAction::ToggleMetronome),
        8 => {
            let start = rng.below(4) as i64 * BAR;
            Action::Transport(TransportAction::SetLoopRange(TickRange::new(
                Tick(start),
                Tick(start + (1 + rng.below(4) as i64) * BAR),
            )))
        }
        9..=10 => Action::Transport(TransportAction::ToggleRecord),
        11 => Action::Transport(TransportAction::DiscardTake),
        12..=13 => {
            // Stop, or start again when stopped.
            Action::Transport(TransportAction::TogglePlay)
        }
        // MIDI input and live notes.
        14..=23 => {
            if !held.is_empty() && rng.chance(50) {
                let key = held.swap_remove(rng.below(held.len()));
                midi.note_off(MidiPortId(0), key);
                return Some(format!("MIDI off {key}"));
            } else {
                let key = 36 + rng.below(48) as u8;
                if midi.note_on(MidiPortId(0), key, 1 + rng.below(127) as u8) {
                    held.push(key);
                }
                return Some(format!("MIDI on {key}"));
            }
        }
        24..=27 => Action::Transport(TransportAction::LiveNote {
            track,
            key: 48 + rng.below(24) as u8,
            velocity: if rng.chance(50) { 100 } else { 0 },
        }),
        // Notes.
        28..=37 => match clip {
            Some((clip, notes)) if notes.len() < MAX_NOTES_PER_CLIP => {
                Action::Edit(EditAction::AddNotes {
                    clip: *clip,
                    notes: random_notes(rng, 8),
                })
            }
            _ => return None,
        },
        38..=43 => match clip {
            Some((clip, notes)) if !notes.is_empty() => {
                let some = notes.iter().copied().filter(|_| rng.chance(30)).collect();
                Action::Edit(EditAction::RemoveNotes {
                    clip: *clip,
                    notes: some,
                })
            }
            _ => return None,
        },
        44..=49 => match clip {
            Some((clip, notes)) if !notes.is_empty() => Action::Edit(EditAction::MoveNotes {
                clip: *clip,
                notes: notes.iter().copied().filter(|_| rng.chance(40)).collect(),
                delta: Tick(rng.below(960) as i64 - 480),
                pitch_delta: rng.below(5) as i32 - 2,
            }),
            _ => return None,
        },
        50..=52 => match clip {
            Some((clip, notes)) if !notes.is_empty() => Action::Edit(EditAction::ResizeNotes {
                clip: *clip,
                notes: notes.clone(),
                delta: Tick(rng.below(960) as i64 - 480),
            }),
            _ => return None,
        },
        // Clips.
        53..=56 => match track {
            Some(track) if clips.len() < MAX_CLIPS => Action::Edit(EditAction::AddClip {
                track,
                clip: NewClip {
                    start: Tick(rng.below(8) as i64 * BAR),
                    length: Tick((1 + rng.below(4) as i64) * BAR),
                    name: "Soak".into(),
                    content: NewClipContent::Midi {
                        notes: random_notes(rng, 16),
                        take_name: String::new(),
                    },
                },
            }),
            _ => return None,
        },
        57..=58 => match clip {
            Some((clip, _)) if clips.len() > 4 => {
                Action::Edit(EditAction::RemoveClips(vec![*clip]))
            }
            _ => return None,
        },
        59..=61 => match clip {
            Some((clip, _)) => Action::Edit(EditAction::MoveClips {
                clips: vec![*clip],
                delta: Tick((rng.below(5) as i64 - 2) * BAR / 2),
                track_delta: 0,
            }),
            None => return None,
        },
        62..=63 => match clip {
            Some((clip, _)) if clips.len() < MAX_CLIPS => Action::Edit(EditAction::CopyClips {
                clips: vec![*clip],
                delta: Tick((1 + rng.below(4) as i64) * BAR),
                track_delta: 0,
            }),
            _ => return None,
        },
        64..=65 => match clip {
            Some((clip, _)) => Action::Edit(EditAction::SetClipLoop {
                clip: *clip,
                loop_length: rng.chance(50).then_some(Tick(BAR)),
                length: Tick((1 + rng.below(4) as i64) * BAR),
            }),
            None => return None,
        },
        // Mixer and project.
        66..=73 => {
            let track = track?;
            let prop = match rng.below(4) {
                0 => ChannelProp::VolumeDb(-(rng.below(30) as f32)),
                1 => ChannelProp::Pan(rng.below(201) as f32 / 100.0 - 1.0),
                2 => ChannelProp::Mute(rng.chance(30)),
                _ => ChannelProp::Solo(rng.chance(20)),
            };
            Action::Edit(EditAction::SetTrackProp {
                tracks: vec![track],
                prop: TrackProp::Channel(prop),
            })
        }
        74..=75 => Action::Edit(EditAction::SetProjectProp(ProjectProp::Tempo(Tempo::new(
            70.0 + rng.below(110) as f64,
        )))),
        // Tracks and devices.
        76..=77 if tracks(app).len() < MAX_TRACKS => {
            let host = app.engine().host();
            let entry = host.catalog().preset_entries().find(|entry| {
                entry.plugin.id == HEXA && komponist_plugin_manager::requires_bundled(&entry.plugin)
            })?;
            Action::Plugin(PluginAction::AddFromPreset {
                plugin: entry.plugin.clone(),
                source: preset_source(rng, &entry.clap_presets)?,
                track: None,
            })
        }
        78 => match track {
            Some(track) if tracks(app).len() > 3 => {
                Action::Edit(EditAction::RemoveTracks(vec![track]))
            }
            _ => return None,
        },
        79..=80 => {
            let track = app.project().track(track?)?;
            let (_, device) = track.channel.instrument()?;
            let host = app.engine().host();
            let source = preset_source(rng, host.clap_presets(device))?;
            Action::Plugin(PluginAction::ApplyClapPreset {
                device: device.id,
                source,
            })
        }
        81..=82 => {
            let device = track.and_then(|t| {
                let p = app.project();
                let t = p.tracks.iter().find(|x| x.id == t)?;
                Some(t.channel.devices.first()?.clone())
            });
            let d = device?;
            Action::Edit(EditAction::SetDeviceBypass {
                device: d.id,
                bypass: !d.bypass,
            })
        }
        // History.
        83..=88 => Action::Edit(EditAction::Undo),
        89..=92 => Action::Edit(EditAction::Redo),
        // Views.
        93..=94 => match clip {
            Some((clip, _)) => Action::Ui(UiAction::OpenClip(*clip)),
            None => return None,
        },
        95 => Action::Ui(UiAction::ToggleMixer),
        96 if rng.chance(20) => {
            *export += 1;
            Action::Project(ProjectAction::StartExport(export_settings(*export)))
        }
        _ => return None,
    };
    let mut what = format!("{action:?}");
    what.truncate(120);
    app.dispatch(action);
    Some(what)
}

fn export_settings(n: u32) -> komponist_app::actions::ExportSettings {
    let folder = common::scratch("soak").join("out");
    komponist_app::actions::ExportSettings {
        range: ExportRange::Loop,
        tail_seconds: 0.2,
        file_name: format!("soak-{n}.wav"),
        ..komponist_app::settings::default_export("Soak", folder)
    }
}

#[test]
fn random_edits_during_playback_cause_no_xrun() {
    let secs = std::env::var("KOMPONIST_SOAK_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok());
    let length = secs.map_or(SHORT, Duration::from_secs);
    let seed = std::env::var("KOMPONIST_SOAK_SEED")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
                | 1
        });
    // 90 % in release builds; debug builds on a loaded machine (parallel builds in `check.sh`) lose
    // more callbacks without any stall in the app (seen: 83 % at load average 12), so they get 75 %.
    // A real lock or stall on the audio thread drops far below either. A shared CI VM sets its own
    // minimum (module docs).
    let min_percent = std::env::var("KOMPONIST_SOAK_MIN_CALLBACKS")
        .ok()
        .map(|v| {
            v.parse::<u64>()
                .ok()
                .filter(|p| (1..=100).contains(p))
                .expect("KOMPONIST_SOAK_MIN_CALLBACKS: a percentage 1 ..= 100")
        })
        .unwrap_or(if cfg!(debug_assertions) { 75 } else { 90 });
    eprintln!("soak: {length:?}, seed {seed}, callback minimum {min_percent} %");
    let mut rng = Rng(seed);

    let (midi, receiver) = TestMidiSource::new();
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    let Some(hexa) = common::shipped_plugin(&host, HEXA) else {
        assert!(
            !std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_some_and(|value| value == "1"),
            "required Hexa fixture is missing"
        );
        eprintln!("skipping: build the verified CLAP fixtures with scripts/build-test-plugins.sh");
        return;
    };
    let mut app = App::headless_with_midi(soak_project(&hexa), receiver);
    let instruments: Vec<_> = app
        .project()
        .tracks
        .iter()
        .map(|track| track.channel.instrument().expect("soak instrument").1.id)
        .collect();
    for device in instruments {
        common::wait_for_layout(&mut app, device);
    }
    if let Some(workers) = std::env::var("KOMPONIST_SOAK_WORKERS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
    {
        app.engine_mut()
            .set_workers(Some(workers))
            .expect("workers");
    }
    eprintln!("soak: workers {:?}", app.engine().worker_status());
    let first = app.project().tracks[0].id;
    app.dispatch(Action::Edit(EditAction::SetTrackProp {
        tracks: vec![first],
        prop: TrackProp::Arm(true),
    }));
    let ctx = Context::default();
    komponist_ui::install(&ctx);
    let mut held = Vec::new();
    let mut exports = 0;
    let mut frames = 0u64;
    let mut worst_frame = Duration::ZERO;
    let mut overrun_at = Vec::new();
    let mut recent: std::collections::VecDeque<(Duration, String)> = Default::default();
    let mut last_export = Duration::ZERO;

    let started = Instant::now();
    let callbacks0 = app.engine().stats().callbacks();
    let overruns0 = app.engine().stats().overruns();
    let xruns0 = app.engine().stats().xruns();
    let mut next_report = Duration::from_secs(60);
    app.dispatch(Action::Transport(TransportAction::TogglePlay));
    while started.elapsed() < length {
        let frame_start = Instant::now();
        // Keep playing most of the time.
        if app.transport() == TransportState::Stopped && !app.is_exporting() && rng.chance(30) {
            app.dispatch(Action::Transport(TransportAction::TogglePlay));
        }
        for _ in 0..rng.below(3) {
            if let Some(what) = act(&mut app, &mut rng, &midi, &mut held, &mut exports) {
                if what.contains("StartExport") {
                    last_export = started.elapsed();
                }
                if recent.len() == 12 {
                    recent.pop_front();
                }
                recent.push_back((started.elapsed(), what));
            }
        }
        // An export in every run, in its middle.
        if exports == 0 && started.elapsed() > length / 2 {
            exports += 1;
            app.dispatch(Action::Project(ProjectAction::StartExport(
                export_settings(exports),
            )));
        }
        let mut out = ctx.run_ui(input(started.elapsed().as_secs_f64()), |ui| app.show(ui));
        out.textures_delta.clear();
        let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
        frames += 1;
        let took = frame_start.elapsed();
        worst_frame = worst_frame.max(took);
        let overruns = app.engine().stats().overruns() - overruns0;
        if overruns > overrun_at.len() as u32 && overrun_at.len() < 10 {
            overrun_at.push(started.elapsed());
            eprintln!(
                "overrun at {:.3?} (peak load {:.0} %, UI frame {took:.1?}, exporting {}, \
                 last export started {:.3?}), after:",
                started.elapsed(),
                app.engine().stats().take_peak_load() * 100.0,
                app.is_exporting(),
                last_export,
            );
            for (at, what) in &recent {
                eprintln!("  {at:.3?} {what}");
            }
        }
        if started.elapsed() > next_report {
            next_report += Duration::from_secs(60);
            let s = app.engine().stats();
            eprintln!(
                "{:>5.0} s: {} callbacks, load {:.0} %, overruns {}, xruns {}, {} tracks, {} exports",
                started.elapsed().as_secs_f64(),
                s.callbacks() - callbacks0,
                s.cpu_load() * 100.0,
                overruns,
                s.xruns() - xruns0,
                app.project().tracks.len(),
                exports
            );
        }
        if let Some(rest) = FRAME.checked_sub(took) {
            std::thread::sleep(rest);
        }
    }
    for key in held {
        midi.note_off(MidiPortId(0), key);
    }
    let elapsed = started.elapsed();
    // Let a running export finish and the engine take the last commands.
    let deadline = Instant::now() + Duration::from_secs(60);
    while app.is_exporting() {
        assert!(Instant::now() < deadline, "the export does not end");
        app.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    app.dispatch(Action::Transport(TransportAction::Stop));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.step();
        if app.engine().pending_commands() == 0 || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let s = app.engine().stats();
    let callbacks = s.callbacks() - callbacks0;
    let overruns = s.overruns() - overruns0;
    let xruns = s.xruns() - xruns0;
    let expected = (elapsed.as_secs_f64() / PERIOD.as_secs_f64()) as u64;
    eprintln!(
        "soak done: {elapsed:.1?}, {frames} UI frames (worst {worst_frame:.1?}), {callbacks} of ~{expected} \
         callbacks, peak load {:.0} %, overruns {overruns} (first at {overrun_at:.1?}), xruns {xruns} \
         (late wake-ups included), {} tracks, {exports} exports, dropped engine events {}",
        s.take_peak_load() * 100.0,
        app.project().tracks.len(),
        app.engine().telemetry().dropped_events(),
    );
    let w = app.engine().worker_stats();
    eprintln!(
        "soak workers: {} batches, {} jobs on workers, {} late waits",
        w.batches(),
        w.worker_jobs(),
        w.late()
    );
    assert_eq!(
        app.engine().pending_commands(),
        0,
        "commands left in the queue"
    );
    assert!(
        callbacks * 100 >= expected * min_percent,
        "the audio thread stalled: {callbacks} of ~{expected} callbacks (minimum {min_percent} %)"
    );
    if cfg!(debug_assertions) {
        eprintln!("(debug build: overruns are checked in release builds only)");
    } else {
        assert_eq!(overruns, 0, "callbacks longer than their period");
    }
    app.shutdown();
}
