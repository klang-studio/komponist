//! Import and export of Standard MIDI Files (#743): placement, undo, refusals, menus, dialogs and
//! drag and drop.

use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui::{Modifiers, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotOptions, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::dialogs::file::{Entry, FileBrowser, Output, Purpose};
use komponist_app::ui_state::{BrowserSegment, StatusKind};
use komponist_app::{Action, App, EditAction, ProjectAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::edits::{self, NewAudioTrack, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::midi_file::{self, MidiFile, Performance};
use komponist_model::{
    Clip, ClipContent, ControllerKind, MAX_DOC_TICK, Meter, Project, Take, Tempo, Tick, TrackId,
};
use komponist_session::midi_export::MidiScope;

use crate::common::ui::{click_at, press_and_move, release, right_click, run_until_ui};
use crate::snapshot_region::{browser_snapshot, dialog_snapshot};

const BAR: i64 = Meter::FOUR_FOUR.ticks_per_bar();

fn part(name: &str, pitch: u8, bars: i64) -> Performance {
    Performance {
        name: name.into(),
        notes: vec![NewNote {
            start: Tick(960),
            length: Tick(bars * BAR - 960),
            pitch,
            velocity: 90,
        }],
        controllers: vec![(Tick(480), ControllerKind::Cc(1), false, 64 << 7)],
        end: Tick(bars * BAR),
    }
}

/// A type 1 file at 98 BPM in 3/4 whose tracks are `parts`.
fn file(dir: &Path, name: &str, parts: &[Performance]) -> PathBuf {
    let path = dir.join(name);
    let meter = Meter { num: 3, den: 4 };
    let bytes = midi_file::write("Song", Tempo::new(98.0), meter, parts).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

fn project() -> Project {
    let mut p = Project::new("Song/Demo");
    p.tempo = Tempo::new(120.0);
    p
}

fn import(app: &mut App, paths: Vec<PathBuf>, target: Option<TrackId>, at: i64) {
    app.dispatch(Action::Project(ProjectAction::ImportMidiPaths {
        paths,
        target,
        at: Tick(at),
    }));
}

fn track() -> NewTrack {
    NewTrack {
        name: None,
        hue: None,
        instrument: None,
        index: None,
        arm_exclusive: false,
    }
}

fn take(clip: &Clip) -> &Take {
    let ClipContent::Midi(midi) = &clip.content else {
        panic!("a MIDI clip");
    };
    midi.active()
}

fn status(app: &App) -> (StatusKind, String) {
    let status = app.ui().status.as_ref().expect("a status message");
    (status.kind, status.text.clone())
}

fn with_midi_track(app: &mut App) -> TrackId {
    app.dispatch(Action::Edit(EditAction::NewMidiTrack));
    app.project().tracks.last().unwrap().id
}

#[test]
fn an_empty_project_gets_tracks_tempo_and_meter_as_one_step() {
    let dir = crate::export::scratch("midi-import-tracks");
    let path = file(
        &dir,
        "song.mid",
        &[part("Bass", 40, 1), part("Lead", 72, 2)],
    );
    let original = project();
    let mut app = App::headless(original.clone());
    import(&mut app, vec![path], None, 0);

    let p = app.project();
    assert!((p.tempo.bpm - 98.0).abs() < 1e-3);
    assert_eq!(p.meter, Meter { num: 3, den: 4 });
    let names: Vec<_> = p.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Bass", "Lead"]);
    for (track, pitch) in p.tracks.iter().zip([40, 72]) {
        let clip = &track.clips[0];
        assert_eq!(clip.start, Tick::ZERO);
        assert_eq!(clip.length.0 % p.meter.ticks_per_bar(), 0, "whole bars");
        let take = take(clip);
        assert_eq!(
            (take.notes[0].start, take.notes[0].pitch),
            (Tick(960), pitch)
        );
        assert_eq!(take.controllers[0].kind, ControllerKind::Cc(1));
        assert_eq!(take.controllers[0].points[0], (Tick(480), 64 << 7));
        assert!(!track.arm);
    }
    let t = Lang::De;
    let text = format!(
        "{} · {}",
        t.status_midi_imported(2),
        t.status_midi_file_tempo()
    );
    assert_eq!(status(&app), (StatusKind::Success, text));
    assert_eq!(app.ui().selection.clips.len(), 2);

    app.dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(**app.project(), original);
}

#[test]
fn a_track_takes_the_first_part_and_the_project_keeps_its_tempo() {
    let dir = crate::export::scratch("midi-import-target");
    let song = file(
        &dir,
        "song.mid",
        &[part("Bass", 40, 2), part("Lead", 72, 1)],
    );
    let next = file(&dir, "next.midi", &[part("Fill", 50, 1)]);
    let (p, first) = edits::add_track(&project(), track()).unwrap();
    let (p, last) = edits::add_track(&p, track()).unwrap();
    let clip = NewClip {
        start: Tick::ZERO,
        length: Tick(BAR),
        name: "Old".into(),
        content: NewClipContent::Midi {
            notes: Vec::new(),
            take_name: String::new(),
        },
    };
    let (p, _) = edits::add_clip(&p, last, clip).unwrap();
    let mut app = App::headless(p);
    import(&mut app, vec![song, next], Some(first), BAR);

    let p = app.project();
    assert_eq!(p.tempo, Tempo::new(120.0));
    assert_eq!(p.meter, Meter::FOUR_FOUR);
    assert_eq!(p.tracks.len(), 3);
    assert_eq!(p.tracks[1].name, "Lead", "further parts go right below");
    let starts: Vec<_> = p.tracks[0].clips.iter().map(|c| c.start).collect();
    assert_eq!(starts[0], Tick(BAR));
    assert!(starts[1] >= p.tracks[0].clips[0].end(), "files in sequence");
    assert!(
        status(&app)
            .1
            .contains(Lang::De.status_midi_project_tempo())
    );
}

#[test]
fn refusals_change_nothing() {
    let dir = crate::export::scratch("midi-import-refusals");
    let good = file(&dir, "good.mid", &[part("Bass", 40, 1)]);
    let bad = dir.join("bad.mid");
    std::fs::write(&bad, "This is not MIDI").unwrap();
    let (p, audio) = edits::add_audio_track(&project(), NewAudioTrack::default()).unwrap();
    let (p, bus) = edits::add_bus(&p, Default::default()).unwrap();
    let t = Lang::De;
    let cases = [
        (vec![good.clone(), bad], None, t.midi_error_invalid()),
        (vec![good.clone(), dir.join("gone.mid")], None, "gone.mid"),
        (
            vec![good.clone()],
            Some(audio),
            t.status_drop_refused_audio(),
        ),
        (vec![good], Some(bus), t.routing_no_clips()),
    ];
    for (paths, target, why) in cases {
        let mut app = App::headless(p.clone());
        import(&mut app, paths, target, 0);
        assert_eq!(**app.project(), p);
        let (kind, text) = status(&app);
        assert_eq!(kind, StatusKind::Problem);
        assert!(text.contains(why), "{text}");
    }
}

#[test]
fn an_import_beyond_the_longest_project_changes_nothing() {
    let dir = crate::export::scratch("midi-import-end");
    let path = file(&dir, "end.mid", &[part("Bass", 40, 1)]);
    let original = project();
    let mut app = App::headless(original.clone());
    import(&mut app, vec![path], None, MAX_DOC_TICK.0 - BAR / 2);
    assert_eq!(**app.project(), original);
    assert!(status(&app).1.contains(Lang::De.midi_error_too_long()));
}

#[test]
fn files_of_one_import_share_the_limits() {
    let dir = crate::export::scratch("midi-import-budget");
    let parts: Vec<_> = (0..200).map(|_| part("Part", 40, 1)).collect();
    let path = file(&dir, "many.mid", &parts);
    let original = project();
    let mut app = App::headless(original.clone());
    import(&mut app, vec![path.clone(), path], None, 0);
    assert_eq!(**app.project(), original);
    assert!(status(&app).1.contains(Lang::De.midi_error_too_large()));
}

#[test]
fn dropped_tempo_changes_are_named_in_a_project_with_clips_too() {
    let dir = crate::export::scratch("midi-import-changes");
    // One note; the tempo is the project's 120 BPM, then 60 BPM.
    let body: &[u8] = &[
        0, 0xff, 0x51, 3, 0x07, 0xa1, 0x20, 0, 0x90, 60, 80, 96, 0x80, 60, 0, //
        0, 0xff, 0x51, 3, 0x0f, 0x42, 0x40, 0, 0xff, 0x2f, 0,
    ];
    let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
    bytes.extend((body.len() as u32).to_be_bytes());
    bytes.extend(body);
    let path = dir.join("changes.mid");
    std::fs::write(&path, bytes).unwrap();
    let mut app = App::headless(project());
    let t = Lang::De;
    import(&mut app, vec![path.clone()], None, 0);
    let imported = t.status_midi_imported(1);
    let first = [
        imported.as_str(),
        t.status_midi_file_tempo(),
        t.status_midi_changes_dropped(),
    ];
    assert_eq!(status(&app).1, first.join(" · "));
    import(&mut app, vec![path], None, 0);
    let second = [imported.as_str(), t.status_midi_changes_dropped()];
    assert_eq!(status(&app).1, second.join(" · "));
}

#[test]
fn the_import_dialog_takes_several_files_and_lists_only_midi() {
    let dir = crate::export::scratch("midi-import-dialog");
    for name in ["a.mid", "b.MIDI", "c.wav", "d.komponist"] {
        std::fs::write(dir.join(name), "").unwrap();
    }
    let mut b = FileBrowser::new(Lang::De, Purpose::ImportMidi, dir.clone(), String::new());
    let names: Vec<_> = b.entries.iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, ["a.mid", "b.MIDI"]);
    b.select(0);
    b.select_with(1, Modifiers::CTRL);
    let both = vec![dir.join("a.mid"), dir.join("b.MIDI")];
    assert_eq!(b.confirm(), Some(Output::ChosenMany(both)));
}

fn harness(app: App) -> Harness<'static, App> {
    let snapshots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let mut h = komponist_ui::snapshot::builder::<App>(1.0)
        .with_size(vec2(1280.0, 800.0))
        .with_options(SnapshotOptions::new().output_path(snapshots))
        .with_max_steps(64)
        .build_ui_state(|ui, app: &mut App| app.show(ui), app);
    h.run_steps(3);
    h
}

fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
    if let Some(cpu) = h.query_by_role_and_label(Role::Status, lang.transport_cpu()) {
        let rect = cpu.rect();
        h.mask(rect.expand(2.0));
    }
}

/// Snapshot name per language.
fn name(lang: Lang, de: &str) -> String {
    match lang {
        Lang::De => format!("{de}-1x"),
        Lang::En => format!("{de}-en-1x"),
    }
}

/// The rectangle of the arrangement node with `role` whose name contains `name`.
fn node(h: &Harness<'static, App>, role: Role, name: &str) -> egui::Rect {
    h.get_all_by_role(role)
        .find(|n| n.accesskit_node().label().is_some_and(|l| l.contains(name)))
        .unwrap_or_else(|| panic!("no {role:?} {name}"))
        .rect()
}

/// Picks the export from the open menu (or the project menu command), types `path` and confirms.
fn save_as(h: &mut Harness<'static, App>, suggested: &str, path: &Path, lang: Lang) {
    h.run_steps(3);
    h.get_by_role_and_label(Role::Dialog, lang.menu_export_midi());
    let field = h.get_by_role_and_label(Role::TextInput, lang.file_name());
    assert_eq!(field.value().as_deref(), Some(suggested));
    field.focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, lang.file_name())
        .type_text(path.with_extension("").to_str().unwrap());
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let (kind, text) = status(h.state());
    let file = path.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        (kind, text),
        (StatusKind::Success, lang.status_midi_exported(file))
    );
}

fn select_all_tracks(h: &mut Harness<'static, App>) {
    let tracks = h.state().project().tracks.iter().map(|t| t.id).collect();
    let mode = SelectMode::Replace;
    let selection = SelectionChange::Tracks { tracks, mode };
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(selection)));
}

fn part_names(path: &Path) -> Vec<String> {
    let file = MidiFile::parse(&std::fs::read(path).unwrap()).unwrap();
    file.parts.into_iter().filter_map(|p| p.name).collect()
}

#[test]
fn clip_track_and_project_export_through_the_file_dialog() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let dir = crate::export::scratch(&format!("midi-export-{lang:?}"));
        let path = file(&dir, "in.mid", &[part("Bass", 40, 1), part("Lead", 72, 1)]);
        let mut app = App::headless(project()).with_lang(lang);
        import(&mut app, vec![path], None, 0);
        let mut h = harness(app);

        let clip = node(&h, Role::GridCell, "Lead").center();
        right_click(&mut h, clip);
        h.get_by_role_and_label(Role::MenuItem, lang.menu_export_midi())
            .click();
        let out = dir.join("clip.mid");
        save_as(&mut h, "Lead.mid", &out, lang);
        assert_eq!(part_names(&out), ["Lead"]);

        // An empty track in the selection does not block the export of the others.
        h.state_mut()
            .dispatch(Action::Edit(EditAction::NewMidiTrack));
        let empty = h.state().project().tracks.last().unwrap().name.clone();
        select_all_tracks(&mut h);
        h.run_steps(3);
        let row = node(&h, Role::Row, &empty).left_center() + vec2(24.0, 0.0);
        right_click(&mut h, row);
        h.get_by_role_and_label(Role::MenuItem, lang.menu_export_midi())
            .click();
        let out = dir.join("selection.mid");
        save_as(&mut h, "Song-Demo.mid", &out, lang);
        assert_eq!(part_names(&out), ["Bass", "Lead"]);
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        select_all_tracks(&mut h);
        h.run_steps(3);

        // Both tracks are selected, so the menu of one exports both.
        let row = node(&h, Role::Row, "Bass").left_center() + vec2(24.0, 0.0);
        right_click(&mut h, row);
        h.get_by_role_and_label(Role::MenuItem, lang.menu_export_midi())
            .click();
        let out = dir.join("tracks.mid");
        save_as(&mut h, "Song-Demo.mid", &out, lang);
        assert_eq!(part_names(&out), ["Bass", "Lead"]);

        click_at(&mut h, row);
        right_click(&mut h, row);
        mask_cpu(&mut h, lang);
        h.snapshot(name(lang, "midi-export-track-menu"));
        h.get_by_role_and_label(Role::MenuItem, lang.menu_export_midi())
            .click();
        let out = dir.join("track.mid");
        save_as(&mut h, "Bass.mid", &out, lang);
        assert_eq!(part_names(&out), ["Bass"]);

        let action = Action::Project(ProjectAction::ExportMidi(MidiScope::Project));
        h.state_mut().dispatch(action);
        let out = dir.join("project.mid");
        save_as(&mut h, "Song-Demo.mid", &out, lang);
        assert_eq!(part_names(&out), ["Bass", "Lead"]);
        results.extend_harness(&mut h);

        // The file holds what the project plays: importing it again gives the same clips.
        let mut again = App::headless(project());
        import(&mut again, vec![out], None, 0);
        let content = |app: &App| -> Vec<_> {
            let clips = app.project().tracks.iter().map(|t| &t.clips[0]);
            clips
                .map(|clip| {
                    let take = take(clip);
                    let note = &take.notes[0];
                    (
                        clip.length,
                        note.start,
                        note.length,
                        note.pitch,
                        take.controllers.clone(),
                    )
                })
                .collect()
        };
        assert_eq!(content(&again), content(h.state()));
    }
    results.unwrap();
}

#[test]
fn an_export_without_notes_only_says_so() {
    let mut app = App::headless(project());
    with_midi_track(&mut app);
    app.dispatch(Action::Project(ProjectAction::ExportMidi(
        MidiScope::Project,
    )));
    let text = Lang::De.status_midi_export_empty().to_owned();
    assert_eq!(status(&app), (StatusKind::Problem, text));
}

#[test]
fn browser_files_drop_on_the_arrangement_and_on_midi_tracks() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let dir = crate::export::scratch(&format!("midi-browser-{lang:?}"));
        file(&dir, "Bass Line.mid", &[part("Bass", 40, 3)]);
        let mut app = App::headless(project()).with_lang(lang);
        app.dispatch(Action::Ui(UiAction::SetBrowserSegment(
            BrowserSegment::Files,
        )));
        app.ui_mut().browser.directory = Some(dir.clone());
        let mut h = harness(app);
        let row = "Bass Line.mid";
        run_until_ui(&mut h, "the file in the browser", |h| {
            h.query_by_role_and_label(Role::ListItem, row).is_some()
        });
        let path_label = komponist_app::dialogs::format::tilde(&dir);
        let path_rect = h.get_by_role_and_label(Role::Label, &path_label).rect();
        h.mask(path_rect);
        results.add(browser_snapshot(&mut h, &name(lang, "midi-browser-files")));

        // On the empty arrangement: a new track.
        let from = h.get_by_role_and_label(Role::ListItem, row).rect().center();
        let empty = egui::pos2(650.0, 150.0);
        press_and_move(&mut h, from, empty, Modifiers::NONE);
        // The length of the preview is read in the background.
        crate::common::ui::settle(&mut h);
        h.mask(path_rect);
        mask_cpu(&mut h, lang);
        h.snapshot(name(lang, "midi-import-drop"));
        release(&mut h, empty, Modifiers::NONE);
        assert_eq!(h.state().project().tracks.len(), 1);
        // On a bar of the 3/4 the project takes from the file, where the preview was.
        let start = h.state().project().tracks[0].clips[0].start;
        let bar = Meter { num: 3, den: 4 }.ticks_per_bar();
        assert_eq!((start.0 % bar, start > Tick::ZERO), (0, true));
        assert_eq!(h.state().project().tracks[0].name, "Bass");

        // On the lane of a MIDI track: a clip there.
        let lane = egui::pos2(900.0, node(&h, Role::Row, "Bass").center().y);
        press_and_move(&mut h, from, lane, Modifiers::NONE);
        release(&mut h, lane, Modifiers::NONE);
        let tracks = &h.state().project().tracks;
        assert_eq!((tracks.len(), tracks[0].clips.len()), (1, 2));
        assert!(tracks[0].clips[1].start > Tick::ZERO);

        // An audio track refuses it.
        let (p, _) = edits::add_audio_track(&project(), NewAudioTrack::default()).unwrap();
        let mut app = App::headless(p.clone()).with_lang(lang);
        app.dispatch(Action::Ui(UiAction::SetBrowserSegment(
            BrowserSegment::Files,
        )));
        app.ui_mut().browser.directory = Some(dir.clone());
        results.extend_harness(&mut h);
        let mut h = harness(app);
        run_until_ui(&mut h, "the file in the browser", |h| {
            h.query_by_role_and_label(Role::ListItem, row).is_some()
        });
        let from = h.get_by_role_and_label(Role::ListItem, row).rect().center();
        let lane = egui::pos2(650.0, 124.0);
        press_and_move(&mut h, from, lane, Modifiers::NONE);
        release(&mut h, lane, Modifiers::NONE);
        assert_eq!(**h.state().project(), p);
        assert_eq!(status(h.state()).1, lang.status_drop_refused_audio());

        let mut browser = FileBrowser::new(lang, Purpose::ImportMidi, dir.clone(), String::new());
        browser.location = "/midi".into();
        browser.entries = ["Bass Line.mid", "Chords.mid"]
            .iter()
            .map(|name| Entry {
                name: (*name).into(),
                path: dir.join(name),
                is_dir: false,
            })
            .collect();
        browser.select(0);
        browser.select_with(1, Modifiers::CTRL);
        let snapshots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
        let mut h = komponist_ui::snapshot::builder::<FileBrowser>(1.0)
            .with_size(vec2(1280.0, 800.0))
            .with_options(SnapshotOptions::new().output_path(snapshots))
            .build_ui_state(
                |ui, b: &mut FileBrowser| {
                    komponist_ui::set_lang(ui.ctx(), b.lang);
                    let _ = komponist_app::dialogs::file::show(ui.ctx(), b);
                },
                browser,
            );
        h.run_steps(3);
        results.add(dialog_snapshot(&mut h, &name(lang, "midi-import-dialog")));
    }
    results.unwrap();
}
