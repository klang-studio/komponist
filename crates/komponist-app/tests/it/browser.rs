//! The browser (WP-44) through `egui_kittest`: segments, Strg F search (typing filters at once,
//! ↑ ↓, Enter adds to the selected track, Esc), favourites (persisted in the settings), folders,
//! double-click, drags (an egui payload of type `PluginRef`, taken by the arrangement and the
//! device chain), presets and takes, and the snapshot next to the S01 browser.

use crate::fake_host;

use egui::Modifiers;
use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::settings::Settings;
use komponist_app::ui_state::{BrowserSegment, DockTab, FocusArea, SidebarArea};
use komponist_app::{Action, App, EditAction, PluginAction, SettingsAction, UiAction};
use komponist_i18n::{Lang, de};
use komponist_model::fixtures::demo_project;
use komponist_model::{ClipId, PluginRef};

use crate::common::ui::{
    click_at, double_click, drag, harness, harness_at, harness_size, key, run_until_ui,
};
use fake_host::{FakeHost, plugin, screens_catalog};

/// The demo with the S01/S05 catalog; Dragonfly Hall Reverb starred as in S01.
fn app() -> App {
    let mut app = App::headless(demo_project()).with_device_host(Box::new(FakeHost::new()));
    app.dispatch(Action::Settings(SettingsAction::ToggleFavorite(plugin(
        &screens_catalog(),
        "hall",
    ))));
    app
}

fn select_track(app: &mut App, index: usize) {
    let track = app.project().tracks[index].id;
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
}

fn mask_cpu(h: &mut Harness<'_, App>) {
    let label = h.state().lang().transport_cpu();
    let cpu = h.get_by_role_and_label(Role::Status, label).rect();
    h.mask(cpu.expand(2.0));
}

#[test]
fn snapshot_next_to_s01() {
    let mut results = SnapshotResults::new();
    for ppp in [1.0, 2.0] {
        let mut app = app();
        select_track(&mut app, 2);
        let mut h = harness_at(app, ppp);
        h.run_steps(2);
        let surge = h.get_by_role_and_label(Role::ListItem, "Surge XT").rect();
        h.hover_at(surge.center());
        h.run_steps(2);
        mask_cpu(&mut h);
        h.snapshot(format!("browser-s01-{ppp}x"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn browser_p2_renders_its_main_views_in_both_languages() {
    use komponist_bridge_protocol::PluginKind;
    use komponist_plugin_manager::catalog::SkippedBundle;
    use komponist_plugin_manager::{ScanProgress, ScanReport, SkippedBundleKind};

    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let report = ScanReport {
            found: 5,
            per_dir: Vec::new(),
            skipped: vec![SkippedBundle {
                path: "/plugins/Unstable.clap".into(),
                reason: "scan process ended with signal 11".into(),
                kind: SkippedBundleKind::Crash,
                plugin_kind: Some(PluginKind::Instrument),
            }],
            finished: std::time::SystemTime::UNIX_EPOCH,
        };
        let mut app = app()
            .with_lang(lang)
            .with_device_host(Box::new(FakeHost::new().with_scan(
                Some(ScanProgress {
                    completed: 34,
                    total: 120,
                }),
                report,
            )));
        select_track(&mut app, 2);
        let mut h = harness(app);
        h.get_by_role_and_label(Role::Status, &lang.browser_scan_progress(34, 120));
        let failures = h
            .get_by_role_and_label(Role::ListItem, lang.browser_not_loaded())
            .rect();
        click_at(&mut h, failures.center());
        assert_eq!(
            h.get_by_role_and_label(Role::ListItem, "Unstable")
                .accesskit_node()
                .description()
                .as_deref(),
            Some(
                format!(
                    "{}. scan process ended with signal 11",
                    lang.browser_failed_crash()
                )
                .as_str()
            ),
        );
        mask_cpu(&mut h);
        h.snapshot(format!("browser-p2-scan-1x-{}", lang.code()));
        results.extend_harness(&mut h);

        h.state_mut()
            .dispatch(Action::Ui(UiAction::SetBrowserSegment(
                BrowserSegment::Presets,
            )));
        h.run_steps(3);
        let panel = h.get_by_role_and_label(Role::List, lang.browser_list());
        let hexa = panel.get_by_role_and_label(Role::ListItem, "Hexa").rect();
        click_at(&mut h, hexa.center());
        let panel = h.get_by_role_and_label(Role::List, lang.browser_list());
        assert!(
            !panel.get_all_by_role(Role::ListItem).any(|node| node
                .accesskit_node()
                .label()
                .as_deref()
                == Some("Init"))
        );
        mask_cpu(&mut h);
        h.snapshot(format!("browser-p2-presets-1x-{}", lang.code()));
        results.extend_harness(&mut h);

        h.state_mut()
            .dispatch(Action::Ui(UiAction::SetBrowserQuery("bass".into())));
        h.run_steps(3);
        let panel = h.get_by_role_and_label(Role::List, lang.browser_list());
        assert!(panel.get_all_by_role(Role::ListItem).any(|node| {
            node.accesskit_node()
                .description()
                .is_some_and(|description| description.contains("Hexa · Bass"))
        }));
        mask_cpu(&mut h);
        h.snapshot(format!("browser-p2-search-1x-{}", lang.code()));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn search_all_clears_the_star_and_segment_filters_without_clearing_the_query() {
    let mut app = app();
    app.ui_mut().browser.favorites_only = true;
    app.dispatch(Action::Ui(UiAction::SetBrowserSegment(
        BrowserSegment::Effects,
    )));
    app.dispatch(Action::Ui(UiAction::SetBrowserQuery("Surge".into())));
    let mut h = harness(app);
    let status = Lang::De.browser_no_results_both();
    h.get_by_label(status);
    let search_all = h
        .get_by_role_and_label(Role::Button, Lang::De.browser_search_all())
        .rect();
    click_at(&mut h, search_all.center());
    assert_eq!(h.state().ui().browser.segment, BrowserSegment::All);
    assert!(!h.state().ui().browser.favorites_only);
    assert_eq!(h.state().ui().browser.query, "Surge");
    h.get_by_role_and_label(Role::ListItem, "Surge XT");
}

#[test]
fn all_searches_the_current_files_directory_without_opening_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Bass Take.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(&path, spec).unwrap();
    wav.write_sample(0_i16).unwrap();
    wav.finalize().unwrap();

    let mut app = app();
    app.dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Files)));
    app.ui_mut().browser.directory = Some(dir.path().into());
    app.dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Browser)));
    app.dispatch(Action::Ui(UiAction::SetBrowserQuery("bass take".into())));
    let mut h = harness(app);
    run_until_ui(&mut h, "the current folder returns an audio match", |h| {
        h.query_by_role_and_label(Role::ListItem, "Bass Take.wav")
            .is_some()
    });
    h.get_by_role_and_label(Role::Heading, &Lang::De.browser_hits(1, "bass take"));
    assert_eq!(h.state().ui().browser.segment, BrowserSegment::All);
}

#[test]
fn files_list_a_link_once_and_keep_its_section_foldable_in_both_languages() {
    for lang in [Lang::De, Lang::En] {
        let dir = tempfile::tempdir().unwrap();
        let samples = dir.path().join("samples");
        let browsing = dir.path().join("browsing");
        std::fs::create_dir(&samples).unwrap();
        std::fs::create_dir(&browsing).unwrap();
        let audio_path = samples.join("Shaker.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&audio_path, spec).unwrap();
        for _ in 0..4_800 {
            wav.write_sample(0_i16).unwrap();
        }
        wav.finalize().unwrap();

        let mut app = app().with_lang(lang);
        for _ in 0..2 {
            app.dispatch(Action::Project(
                komponist_app::actions::ProjectAction::ImportAudioPaths {
                    paths: vec![audio_path.clone()],
                    target: None,
                    at: komponist_model::Tick(0),
                },
            ));
        }
        let imported_sources = app
            .project()
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .filter_map(|clip| match &clip.content {
                komponist_model::ClipContent::Audio(audio) => Some(&audio.file.abs),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(imported_sources, [&audio_path, &audio_path]);

        app.dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Files)));
        app.ui_mut().browser.directory = Some(browsing);
        let mut h = harness(app);
        let heading = h.get_by_role_and_label(Role::ListItem, lang.browser_project_audio());
        let heading_center = heading.rect().center();
        assert_eq!(heading.accesskit_node().data().is_expanded(), Some(true));
        let item = h.get_by_role_and_label(Role::ListItem, "Shaker.wav");
        let description = item.accesskit_node().description().unwrap();
        assert!(description.contains(&lang.browser_audio_uses(2)));
        assert!(description.contains(lang.browser_audio_mono()));

        click_at(&mut h, heading_center);
        assert!(
            h.query_by_role_and_label(Role::ListItem, "Shaker.wav")
                .is_none()
        );
        click_at(&mut h, heading_center);
        h.get_by_role_and_label(Role::ListItem, "Shaker.wav");

        h.state_mut()
            .dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Browser)));
        h.state_mut()
            .dispatch(Action::Ui(UiAction::SetBrowserQuery("shaker".into())));
        h.run();
        h.get_by_role_and_label(Role::ListItem, "Shaker.wav");
        h.get_by_role_and_label(Role::Heading, &lang.browser_hits(1, "shaker"));
    }
}

#[test]
fn a_preset_star_is_persisted_and_a_drag_names_its_track_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let engine = komponist_session::engine_sync::EngineSync::null(Box::new(FakeHost::new()));
    let doc = komponist_model::Document::new(demo_project());
    let mut app = App::new(doc, engine, Settings::default(), Some(path.clone()));
    let catalog = screens_catalog();
    let hexa = catalog
        .preset_entries()
        .find(|entry| entry.plugin.name == "Hexa")
        .unwrap();
    let source = hexa
        .clap_presets
        .iter()
        .find(|preset| preset.name == "FM Bass")
        .unwrap()
        .source
        .clone();
    app.dispatch(Action::Ui(UiAction::SetBrowserSegment(
        BrowserSegment::Presets,
    )));
    app.dispatch(Action::Ui(UiAction::SetBrowserQuery("FM Bass".into())));
    let mut h = harness(app);
    let star = h
        .get_by_role_and_label(Role::Button, &Lang::De.browser_star("FM Bass"))
        .rect();
    click_at(&mut h, star.center());
    assert!(
        Settings::load(&path)
            .unwrap()
            .favorites
            .contains_preset(&hexa.plugin, &source)
    );

    let target = h.state().project().tracks[4].id;
    let header = h
        .get_all_by_role(Role::Row)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Spur Keys"))
        })
        .unwrap()
        .rect();
    let source_row = row(&h, "FM Bass");
    drag(&mut h, source_row.center(), header.center());
    assert!(h.state().dispatched().any(|action| matches!(action,
        Action::Plugin(PluginAction::DropPreset { plugin, source: dragged_source, target: DropTarget::Track(track) })
            if plugin == &hexa.plugin && dragged_source == &source && *track == target
    )));
}

#[test]
fn scanned_device_names_in_browser_and_instrument_picker_in_both_languages() {
    use komponist_bridge_protocol::PluginKind;
    use komponist_model::Project;
    use komponist_plugin_contract::native_layout::LocalizedPlugin;
    use komponist_plugin_manager::Catalog;

    let mut descriptor = fake_host::descriptor(
        "org.example.synth",
        "Catalog descriptor original",
        PluginKind::Instrument,
        &["instrument", "synthesizer"],
    );
    descriptor.localized = Some(LocalizedPlugin {
        default_locale: "en".into(),
        names: [
            ("en".into(), "Catalog Synth".into()),
            ("de".into(), "Katalog-Synthesizer".into()),
        ]
        .into(),
        descriptions: Default::default(),
    });
    let mut catalog = Catalog::default();
    catalog.set_scanned(&[descriptor]);
    let mut results = SnapshotResults::new();
    for (lang, name) in [
        (Lang::De, "Katalog-Synthesizer"),
        (Lang::En, "Catalog Synth"),
    ] {
        let app = App::headless(Project::new("Catalog"))
            .with_lang(lang)
            .with_device_host(Box::new(FakeHost::new().with_catalog(catalog.clone())));
        let mut h = harness(app);
        h.get_by_role_and_label(Role::ListItem, name);
        let cpu = h
            .get_by_role_and_label(Role::Status, lang.transport_cpu())
            .rect();
        h.state_mut()
            .dispatch(Action::Ui(UiAction::OpenNewTrackDialog));
        h.run_steps(3);
        h.get_by_role_and_label(Role::ListBoxOption, name);
        assert!(h.query_by_label("Catalog descriptor original").is_none());
        h.mask(cpu.expand(2.0));
        h.snapshot(format!("scanned-device-picker-{}-1x", lang.code()));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

// ------------------------------------------------------------------------------------------------
// Pointer and key helpers

fn row(h: &Harness<'_, App>, name: &str) -> egui::Rect {
    h.get_by_role_and_label(Role::ListItem, name).rect()
}

fn row_names(h: &Harness<'_, App>) -> Vec<String> {
    h.get_by_role_and_label(Role::List, de::BROWSER_LIST)
        .get_all_by_role(Role::ListItem)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn adds(app: &App) -> Vec<(PluginRef, DropTarget)> {
    app.dispatched()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::Add { plugin, target }) => {
                Some((plugin.clone(), target.clone()))
            }
            _ => None,
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------
// Segments, sections, folders

#[test]
fn segments_filter_the_list() {
    let mut h = harness(app());
    let segments = h.get_by_role_and_label(Role::RadioGroup, de::BROWSER_SEGMENTS);
    let instr = segments
        .get_by_role_and_label(Role::RadioButton, "Instr.")
        .rect();
    click_at(&mut h, instr.center());
    assert_eq!(h.state().ui().browser.segment, BrowserSegment::Instruments);
    let rows = row_names(&h);
    assert!(rows.contains(&"Surge XT".to_owned()));
    assert!(!rows.iter().any(|r| r.starts_with("LSP")));
    let fx = h.get_by_role_and_label(Role::RadioButton, "Effekte").rect();
    click_at(&mut h, fx.center());
    let rows = row_names(&h);
    assert!(!rows.contains(&"Surge XT".to_owned()));
    let folder = h
        .get_by_role_and_label(Role::ListItem, "Hall und Delay")
        .rect();
    click_at(&mut h, folder.center());
    h.get_by_role_and_label(Role::ListItem, "Dragonfly Hall Reverb");
    let presets = h.get_by_role_and_label(Role::RadioButton, "Presets").rect();
    click_at(&mut h, presets.center());
    assert_eq!(h.state().ui().browser.segment, BrowserSegment::Presets);
    let list = h.get_by_role_and_label(Role::List, de::BROWSER_LIST);
    assert!(
        list.query_by_role_and_label(Role::ListItem, "Presets")
            .is_some()
    );
    let files = h.get_by_role_and_label(Role::Button, "Dateien").rect();
    click_at(&mut h, files.center());
    h.get_by_role_and_label(Role::Label, de::BROWSER_NO_TAKES);
    h.get_by_role_and_label(Role::Label, de::BROWSER_NO_EXPORTS);
}

#[test]
fn folders_open_and_close() {
    let mut h = harness(app());
    // S01: the category folders start closed.
    assert!(!row_names(&h).contains(&"Dragonfly Plate Reverb".to_owned()));
    let folder = h.get_by_role_and_label(Role::ListItem, "Hall und Delay");
    assert_eq!(folder.accesskit_node().data().is_expanded(), Some(false));
    let r = folder.rect();
    click_at(&mut h, r.center());
    let rows = row_names(&h);
    let i = rows.iter().position(|r| r == "Hall und Delay").unwrap();
    assert_eq!(
        rows[i + 1..i + 6],
        [
            "Delay",
            "Hall",
            "Dragonfly Early Reflections",
            "Dragonfly Hall Reverb",
            "Dragonfly Plate Reverb"
        ]
    );
    assert_eq!(
        h.get_by_role_and_label(Role::ListItem, "Hall und Delay")
            .accesskit_node()
            .data()
            .is_expanded(),
        Some(true)
    );
    click_at(&mut h, r.center());
    assert!(!row_names(&h).contains(&"Dragonfly Plate Reverb".to_owned()));
}

#[test]
fn large_file_browser_creates_visible_nodes_and_scrolls_to_a_keyboard_mark() {
    let directory = tempfile::tempdir().unwrap();
    let folder_count = 120;
    let folder_name = |index| format!("Library {index:03}");
    for index in 0..folder_count {
        std::fs::create_dir(directory.path().join(folder_name(index))).unwrap();
    }
    let mut app = app();
    app.dispatch(Action::Ui(UiAction::SetBrowserSegment(
        BrowserSegment::Files,
    )));
    app.ui_mut().browser.directory = Some(directory.path().to_path_buf());
    let mut h = harness(app);
    let first = folder_name(0);
    let last = folder_name(folder_count - 1);
    run_until_ui(&mut h, "the directory listed", |h| {
        h.query_by_role_and_label(Role::ListItem, &first).is_some()
    });
    assert!(h.query_by_role_and_label(Role::ListItem, &last).is_none());

    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::F);
    h.run_steps(2);
    assert!(
        h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
            .is_focused()
    );
    // The first three file rows are the header, current path and parent folder.
    let last_index = 3 + folder_count - 1;
    h.state_mut().ui_mut().browser.highlighted = Some(last_index - 1);
    key(&mut h, egui::Key::ArrowDown);
    h.run_steps(48);
    assert_eq!(h.state().ui().browser.highlighted, Some(last_index));
    let selected = h.get_by_role_and_label(Role::ListItem, &last);
    assert_eq!(selected.accesskit_node().is_selected(), Some(true));
    assert!(h.query_by_role_and_label(Role::ListItem, &first).is_none());
    key(&mut h, egui::Key::Enter);
    assert_eq!(
        h.state().ui().browser.directory.as_deref(),
        Some(directory.path().join(last).as_path())
    );
}

// ------------------------------------------------------------------------------------------------
// S05 "Browser-Suche": Strg F, typing filters at once, ↑ ↓ choose, Enter adds to the selected track.

#[test]
fn search_types_filters_moves_and_adds_to_the_selected_track() {
    let mut app = app();
    select_track(&mut app, 3);
    let pad = app.project().tracks[3].id;
    let mut h = harness(app);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::F);
    h.run_steps(2);
    assert_eq!(h.state().ui().focus, FocusArea::Browser);
    assert!(
        h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
            .is_focused()
    );
    h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
        .type_text("hall");
    h.run_steps(2);
    assert_eq!(h.state().ui().browser.query, "hall");
    h.get_by_role_and_label(Role::Heading, &Lang::De.browser_hits(8, "hall"));
    // The first hit is marked: the internal "Hall".
    let first = h.get_by_role_and_label(Role::ListItem, "Hall");
    assert_eq!(first.accesskit_node().is_selected(), Some(true));
    // ↓ moves through the category hits, including the bundled Delay.
    for _ in 0..3 {
        if h.get_by_role_and_label(Role::ListItem, "Dragonfly Hall Reverb")
            .accesskit_node()
            .is_selected()
            == Some(true)
        {
            break;
        }
        key(&mut h, egui::Key::ArrowDown);
    }
    let next = h.get_by_role_and_label(Role::ListItem, "Dragonfly Hall Reverb");
    assert_eq!(next.accesskit_node().is_selected(), Some(true));
    key(&mut h, egui::Key::Enter);
    let hall = plugin(&screens_catalog(), "hall");
    assert_eq!(adds(h.state()), [(hall, DropTarget::Track(pad))]);
    let chain = &h.state().project().tracks[3].channel.devices;
    assert_eq!(chain.last().unwrap().plugin.name, "Dragonfly Hall Reverb");
    // The dock shows the chain; the field keeps the focus for the next search.
    assert_eq!(h.state().ui().layout.dock_tab, DockTab::Devices);
    assert!(
        h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
            .is_focused()
    );
    // Esc clears the text, a second Esc leaves the field.
    key(&mut h, egui::Key::Escape);
    assert_eq!(h.state().ui().browser.query, "");
    assert!(
        h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
            .is_focused()
    );
    key(&mut h, egui::Key::Escape);
    assert!(
        !h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
            .is_focused()
    );
}

#[test]
fn enter_on_an_instrument_adds_a_track_and_an_effect_needs_a_track() {
    let mut h = harness(app());
    let tracks = h.state().project().tracks.len();
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::F);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH)
        .type_text("surge");
    h.run_steps(2);
    key(&mut h, egui::Key::Enter);
    let p = h.state().project();
    assert_eq!(p.tracks.len(), tracks + 1);
    assert_eq!(
        p.tracks.last().unwrap().channel.devices[0].plugin.name,
        "Surge XT"
    );
    // An effect without a selected track: the status bar says why nothing happens.
    h.state_mut().ui_mut().selection.tracks.clear();
    let field = h.get_by_role_and_label(Role::TextInput, de::BROWSER_SEARCH);
    field.type_text("x"); // "surgex": no hits
    h.run_steps(2);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetBrowserQuery("Airwindows".into())));
    h.run_steps(2);
    let row = row(&h, "Airwindows Consolidated");
    double_click(&mut h, row.center());
    let status = h.state().ui().status.as_ref().map(|s| s.text.clone());
    assert_eq!(status.as_deref(), Some("Effekte brauchen eine Spur"));
}

// ------------------------------------------------------------------------------------------------
// Favourites: the star, persisted in the settings.

#[test]
fn the_star_toggles_a_favourite_and_the_settings_keep_it() {
    let dir = std::env::temp_dir().join(format!("komponist-wp44-fav-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("settings.json");
    let engine = komponist_session::engine_sync::EngineSync::null(Box::new(FakeHost::new()));
    let doc = komponist_model::Document::new(demo_project());
    let app = App::new(doc, engine, Settings::default(), Some(path.clone()));
    let mut h = harness(app);
    let star_label = Lang::De.browser_star("Surge XT");
    let star = h
        .get_all_by_role_and_label(Role::Button, &star_label)
        .next()
        .unwrap();
    assert_eq!(star.accesskit_node().toggled(), Some(Toggled::False));
    let r = star.rect();
    click_at(&mut h, r.center());
    let surge = plugin(&screens_catalog(), "surge");
    assert!(h.state().settings().favorites.contains(&surge));
    assert_eq!(
        row_names(&h)
            .iter()
            .filter(|name| name.as_str() == "Surge XT")
            .count(),
        1
    );
    let filter = h
        .get_by_role_and_label(Role::Button, de::BROWSER_STAR_FILTER)
        .rect();
    click_at(&mut h, filter.center());
    assert!(h.state().ui().browser.favorites_only);
    assert_eq!(row_names(&h), ["Hexa", "Klopfer", "Surge XT"]);
    // Saved: a new app with the file shows it as a favourite.
    let saved = Settings::load(&path).unwrap();
    assert!(saved.favorites.contains(&surge));
    let engine = komponist_session::engine_sync::EngineSync::null(Box::new(FakeHost::new()));
    let doc = komponist_model::Document::new(demo_project());
    let h2 = harness(App::new(doc, engine, saved, None));
    let saved_star = h2.get_by_role_and_label(Role::Button, &star_label);
    assert_eq!(saved_star.accesskit_node().toggled(), Some(Toggled::True));
    // And off again.
    let star = h
        .get_all_by_role_and_label(Role::Button, &star_label)
        .next()
        .unwrap()
        .rect();
    click_at(&mut h, star.center());
    assert!(!Settings::load(&path).unwrap().favorites.contains(&surge));
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------
// Double-click and drag

#[test]
fn double_click_on_an_instrument_makes_a_track() {
    let mut h = harness(app());
    let tracks = h.state().project().tracks.len();
    let surge = h
        .get_all_by_role_and_label(Role::ListItem, "Dexed")
        .next()
        .unwrap()
        .rect();
    double_click(&mut h, surge.center());
    let p = h.state().project();
    assert_eq!(p.tracks.len(), tracks + 1);
    assert_eq!(
        p.tracks.last().unwrap().channel.devices[0].plugin.name,
        "Dexed"
    );
    assert_eq!(adds(h.state())[0].1, DropTarget::NewTrack { index: None });
}

#[test]
fn a_row_dragged_onto_a_track_header_loads_the_instrument() {
    let mut h = harness(app());
    let keys = h.state().project().tracks[4].id;
    let row = row(&h, "Surge XT");
    let header = h
        .get_all_by_role(Role::Row)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Spur Keys"))
        })
        .unwrap()
        .rect();
    drag(&mut h, row.center(), header.center());
    let p = h.state().project();
    assert_eq!(
        p.track(keys).unwrap().channel.devices[0].plugin.name,
        "Surge XT"
    );
    assert_eq!(
        adds(h.state()),
        [(plugin(&screens_catalog(), "surge"), DropTarget::Track(keys))]
    );
}

#[test]
fn a_drag_can_reach_a_track_behind_the_compact_browser_and_closes_it() {
    let mut h = harness_size(app(), egui::vec2(1024.0, 700.0), 1.0);
    h.run_steps(3);
    let keys = h.state().project().tracks[4].id;
    let target = h
        .get_all_by_role(Role::Row)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Spur Keys"))
        })
        .unwrap()
        .rect()
        .center();
    h.state_mut()
        .dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Browser)));
    h.run_steps(3);
    let from = row(&h, "Surge XT").center();
    drag(&mut h, from, target);
    assert_eq!(
        adds(h.state()),
        [(plugin(&screens_catalog(), "surge"), DropTarget::Track(keys))]
    );
    assert_eq!(h.state().ui().layout.overlay, None);
}

#[test]
fn a_row_dragged_onto_the_empty_area_makes_a_track() {
    let mut h = harness(app());
    let tracks = h.state().project().tracks.len();
    let row = row(&h, "Surge XT");
    let drop = crate::common::ui::arrangement_drop_area(&h).center();
    drag(&mut h, row.center(), drop);
    assert_eq!(h.state().project().tracks.len(), tracks + 1);
}

// ------------------------------------------------------------------------------------------------
// Projekt (takes)

#[test]
fn takes_are_listed_and_open_their_clip() {
    let p = demo_project();
    let clip: ClipId = p.tracks[2].clips[0].id;
    let (p, _) = komponist_model::edits::add_take(&p, clip, "Take 1".into()).unwrap();
    let (p, _) = komponist_model::edits::add_take(&p, clip, "Take 2".into()).unwrap();
    let mut app = App::headless(p).with_device_host(Box::new(FakeHost::new()));
    // Files also shows filesystem navigation. Use an empty fixture directory so this take
    // interaction never depends on the owner's home folder or its directory count.
    app.dispatch(Action::Ui(UiAction::SetBrowserSegment(
        BrowserSegment::Files,
    )));
    app.ui_mut().browser.directory = Some(crate::export::scratch("browser-takes"));
    let mut h = harness(app);
    let rows = row_names(&h);
    assert_eq!(
        rows,
        [
            Lang::De.browser_parent_folder(),
            Lang::De.browser_project_audio(),
            "Take 1 · Lead",
            "Take 2 · Lead"
        ]
    );
    let take = row(&h, "Take 1 · Lead");
    double_click(&mut h, take.center());
    assert!(
        h.state()
            .dispatched()
            .any(|a| *a == Action::Edit(EditAction::SelectTake { clip, take: 1 }))
    );
    assert_eq!(h.state().ui().editor.clip, Some(clip));
}

#[test]
fn files_preview_defaults_on_and_space_only_controls_the_focused_file() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let dir = tempfile::tempdir().unwrap();
        let audio_path = dir.path().join("Sweep.wav");
        let samples: Vec<_> = (0..24_000)
            .map(|i| (i as f32 * 0.16).sin() * i as f32 / 24_000.0 * 0.8)
            .collect();
        komponist_audiofile::fixtures::write_wav(&audio_path, &samples, 48_000).unwrap();

        let mut app = app().with_lang(lang);
        app.dispatch(Action::Project(
            komponist_app::actions::ProjectAction::ImportAudioPaths {
                paths: vec![audio_path],
                target: None,
                at: komponist_model::Tick(0),
            },
        ));
        select_track(&mut app, 2);
        app.dispatch(Action::Ui(UiAction::OpenSidebar(SidebarArea::Files)));
        app.ui_mut().browser.directory = Some("../komponist-audiofile/tests/fixtures".into());
        app.engine_mut().hold_engine().unwrap();
        let mut h = harness(app);
        run_until_ui(&mut h, "the preview file is listed", |h| {
            h.query_by_role_and_label(Role::ListItem, "Sweep.wav")
                .is_some()
        });
        let file = h.get_by_role_and_label(Role::ListItem, "Sweep.wav").rect();
        let auto = lang.browser_preview_auto();
        assert_eq!(
            h.get_by_role_and_label(Role::Button, auto)
                .accesskit_node()
                .data()
                .toggled(),
            Some(Toggled::True)
        );

        click_at(&mut h, file.center());
        let playing = |h: &Harness<'_, App>| {
            !h.get_by_role_and_label(Role::Button, lang.browser_preview_stop())
                .accesskit_node()
                .data()
                .is_disabled()
        };
        assert!(playing(&h));
        key(&mut h, egui::Key::Space);
        assert!(!playing(&h));
        key(&mut h, egui::Key::Space);
        assert!(playing(&h));
        assert_eq!(
            h.state().engine().transport(),
            komponist_engine::TransportState::Stopped
        );

        let stop = h
            .get_by_role_and_label(Role::Button, lang.browser_preview_stop())
            .rect();
        click_at(&mut h, stop.center());
        assert!(!playing(&h));
        let button = h.get_by_role_and_label(Role::Button, auto).rect();
        click_at(&mut h, button.center());
        click_at(&mut h, file.center());
        assert!(!playing(&h));
        let search = h
            .get_by_role_and_label(Role::TextInput, lang.browser_search())
            .rect();
        click_at(&mut h, search.center());
        key(&mut h, egui::Key::Space);
        assert!(!playing(&h));
        assert_eq!(
            h.state().engine().transport(),
            komponist_engine::TransportState::Stopped
        );

        // Drive the held engine to a fixed position once the waveform is available.
        click_at(&mut h, file.center());
        key(&mut h, egui::Key::Space);
        let waveform = lang.browser_preview_waveform();
        run_until_ui(&mut h, "the preview waveform is loaded", |h| {
            h.query_by_role_and_label(Role::Image, waveform).is_some()
        });
        assert!(h.state_mut().engine_mut().run_held(12_000, &[], 0));
        h.run_steps(2);
        h.get_by_role_and_label(Role::Label, &lang.browser_preview_position("0:00.2"));
        assert!(playing(&h));
        click_at(&mut h, button.center());
        h.hover_at(egui::pos2(0.0, 0.0));
        h.run_steps(2);
        mask_cpu(&mut h);
        let name = if lang == Lang::En {
            "files-preview-en"
        } else {
            "files-preview"
        };
        h.snapshot(name);
        results.extend_harness(&mut h);
    }
    results.unwrap();
}
