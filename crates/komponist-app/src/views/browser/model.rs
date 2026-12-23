//! The Browser P2 rows, their stable folder keys, and their activation actions.

use std::collections::BTreeSet;
use std::path::Path;

use komponist_bridge_protocol::PluginKind;
use komponist_i18n::Lang;
use komponist_model::{ClipContent, ClipId, PluginRef, Project, TrackId};
use komponist_plugin_contract::clap_presets::{ClapPreset, ClapPresetSource};
use komponist_plugin_manager::{Catalog, CatalogEntry, EffectCategory, requires_bundled};

use crate::actions::{Action, DropTarget, EditAction, PluginAction, UiAction};
use crate::settings::Favorites;
use crate::ui_state::{BrowserSegment, DockTab};
use crate::views::format_tag;

/// Tag of a take and a MIDI file row.
pub const MIDI_TAG: &str = "MIDI";
/// Tag of an export row (`browserView`: `plain(n,'WAV')`).
pub const EXPORT_TAG: &str = "WAV";

/// The labels of the segments in order (`segs`).
pub fn segment_labels(lang: Lang) -> [&'static str; 4] {
    [
        lang.browser_segment_all(),
        lang.browser_segment_instruments(),
        lang.browser_segment_effects(),
        lang.browser_presets(),
    ]
}

/// A take: „Take 2 · Lead“.
pub fn take_row_name(take: &str, track: &str) -> String {
    format!("{take} · {track}")
}

/// The effect categories in browser order.
const CATEGORIES: [EffectCategory; 5] = [
    EffectCategory::EqFilter,
    EffectCategory::Dynamics,
    EffectCategory::ReverbDelay,
    EffectCategory::Modulation,
    EffectCategory::Other,
];

/// The language-independent id of an effect category, for folder keys.
fn category_id(category: EffectCategory) -> &'static str {
    match category {
        EffectCategory::EqFilter => "eq-filter",
        EffectCategory::Dynamics => "dynamics",
        EffectCategory::ReverbDelay => "reverb-delay",
        EffectCategory::Modulation => "modulation",
        EffectCategory::Other => "other",
    }
}

/// What a row is.
#[derive(Debug, Clone, PartialEq)]
pub enum RowKind {
    /// A static heading for a flat result group.
    Section,
    /// The boundary between bundled devices and installed plugins.
    Separator,
    /// Progress of the scanner in the place of the installed plugin rows.
    ScanProgress(Option<komponist_plugin_manager::ScanProgress>),
    /// A failed probe with the full diagnostic as a tooltip and a retry menu.
    ScanFailure(std::path::PathBuf),
    /// A filesystem directory.
    Directory(std::path::PathBuf),
    /// An audio file, with metadata when it can be opened.
    AudioFile {
        path: std::path::PathBuf,
        file: Option<komponist_model::AudioFile>,
    },
    /// A MIDI file on disk.
    MidiFile(std::path::PathBuf),
    /// Text without action: a category sub-header in the Effekte segment, „Noch keine Aufnahmen“.
    Plain,
    /// A plugin of the catalog.
    Plugin {
        /// Its reference (the drag payload).
        plugin: PluginRef,
        /// Instrument or effect.
        kind: PluginKind,
        /// Starred.
        favorite: bool,
    },
    /// A folder that opens and closes (a category, Takes, Exporte).
    Folder {
        /// Key in `BrowserView::collapsed`.
        key: String,
        /// Open.
        expanded: bool,
    },
    /// An advertised preset of a catalog plugin.
    Preset {
        plugin: PluginRef,
        source: ClapPresetSource,
        favorite: bool,
        device_name: String,
    },
    /// A recorded take.
    Take {
        /// The clip.
        clip: ClipId,
        /// Take index.
        take: usize,
    },
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// What it is.
    pub kind: RowKind,
    /// The text.
    pub name: String,
    /// Device-authored description for the tooltip and accessibility tree.
    pub description: Option<String>,
    /// Muted context (provider or category) in flat results.
    pub suffix: Option<String>,
    /// The tag on the right: format ("CLAP"), count ("4"), "MIDI"; empty = none.
    pub tag: String,
    /// Folder depth (indent 12 per level).
    pub level: u8,
}

impl Row {
    pub(super) fn new(
        kind: RowKind,
        name: impl Into<String>,
        tag: impl Into<String>,
        level: u8,
    ) -> Row {
        Row {
            kind,
            name: name.into(),
            description: None,
            suffix: None,
            tag: tag.into(),
            level,
        }
    }

    fn section(name: impl Into<String>) -> Row {
        Row::new(RowKind::Section, name, "", 0)
    }

    fn plain(name: impl Into<String>, level: u8) -> Row {
        Row::new(RowKind::Plain, name, "", level)
    }

    /// A key unique within its section (egui ids, tests). The origin distinguishes a bundled
    /// CLAP from an external CLAP with the same ID.
    pub fn key(&self) -> String {
        match &self.kind {
            RowKind::Plugin { plugin, .. } => {
                let bundled = requires_bundled(plugin);
                format!("plugin:{:?}:{bundled}:{}", plugin.format, plugin.id)
            }
            RowKind::Folder { key, .. } => format!("folder:{key}"),
            RowKind::Preset { plugin, source, .. } => format!(
                "preset:{:?}:{}:{}:{source:?}",
                plugin.format, plugin.id, plugin.module
            ),
            RowKind::Separator => "external-separator".to_owned(),
            RowKind::ScanProgress(_) => "scan-progress".to_owned(),
            RowKind::ScanFailure(path) => format!("scan-failure:{}", path.display()),
            RowKind::Directory(path) => format!("dir:{}", path.display()),
            RowKind::AudioFile { path, .. } => format!("audio:{}", path.display()),
            RowKind::MidiFile(path) => format!("midi:{}", path.display()),
            RowKind::Take { clip, take } => format!("take:{}:{take}", clip.0),
            RowKind::Section | RowKind::Plain => format!("text:{}", self.name),
        }
    }

    /// Whether ↑ ↓ and a click can highlight it (everything but sections and plain text).
    pub fn selectable(&self) -> bool {
        !matches!(
            self.kind,
            RowKind::Section | RowKind::Plain | RowKind::Separator | RowKind::ScanProgress(_)
        )
    }

    /// Whether Enter or a double-click does something with it (plugins, presets, takes).
    pub fn activatable(&self) -> bool {
        matches!(
            self.kind,
            RowKind::Plugin { .. } | RowKind::Preset { .. } | RowKind::Take { .. }
        )
    }
}

/// What the rows are built from.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    /// The plugins.
    pub catalog: &'a Catalog,
    /// Starred plugins.
    pub favorites: &'a Favorites,
    /// Segment.
    pub segment: BrowserSegment,
    /// Search text (trimmed here).
    pub query: &'a str,
    /// Collapsed folder keys.
    pub collapsed: &'a BTreeSet<String>,
    /// The project (linked audio sources and takes).
    pub project: &'a Project,
    /// This session's WAV exports, oldest first.
    pub exports: &'a [std::path::PathBuf],
}

/// The folder key of `label` in `section`: ids, not texts, so a language switch keeps the
/// folders open and closed.
pub fn folder_key(section: &str, label: &str) -> String {
    format!("{section}/{label}")
}

/// The section ids of the folder keys.
mod section {
    pub const EFFECTS: &str = "effects";
    pub const MIDI_EFFECTS: &str = "midi-effects";
    pub const PRESETS: &str = "presets";
}

/// The categories, preset providers and failure groups closed on first display.
pub fn default_collapsed(catalog: &Catalog) -> Vec<String> {
    let mut keys: Vec<String> = CATEGORIES
        .iter()
        .map(|c| folder_key(section::EFFECTS, category_id(*c)))
        .collect();
    keys.extend(
        catalog
            .preset_entries()
            .map(|entry| preset_key(entry, None)),
    );
    keys.extend(
        ["instruments", "effects", "midi-effects", "unclassified"]
            .map(|area| folder_key("not-loaded", area)),
    );
    keys
}

/// The browser label of an effect category.
fn category_label(lang: Lang, category: EffectCategory) -> &'static str {
    match category {
        EffectCategory::EqFilter => lang.browser_category_eq_filter(),
        EffectCategory::Dynamics => lang.browser_category_dynamics(),
        EffectCategory::ReverbDelay => lang.browser_category_reverb_delay(),
        EffectCategory::Modulation => lang.browser_category_modulation(),
        EffectCategory::Other => lang.browser_category_other(),
    }
}

/// The rows for the selected segment without a favourites filter.
pub fn rows(lang: Lang, input: &Input<'_>) -> Vec<Row> {
    rows_filtered(lang, input, false, None)
}

/// The rows for the current Browser filter and query.
pub(super) fn rows_filtered(
    lang: Lang,
    input: &Input<'_>,
    starred: bool,
    project_dir: Option<&Path>,
) -> Vec<Row> {
    let query = input.query.trim();
    if input.segment == BrowserSegment::Files {
        files(lang, input, query, project_dir)
    } else if query.is_empty() && !starred {
        browse(lang, input)
    } else {
        search(lang, input, query, starred, project_dir)
    }
}

fn plugin_row(lang: Lang, input: &Input<'_>, entry: &CatalogEntry, level: u8) -> Row {
    let mut row = Row::new(
        RowKind::Plugin {
            plugin: entry.plugin.clone(),
            kind: entry.kind,
            favorite: input.favorites.contains(&entry.plugin),
        },
        entry_name(lang, entry),
        if requires_bundled(&entry.plugin) {
            ""
        } else {
            format_tag(lang, entry.plugin.format)
        },
        level,
    );
    row.description = entry.description(lang.code()).map(str::to_owned);
    row
}

fn entry_name(lang: Lang, entry: &CatalogEntry) -> String {
    entry.display_name(lang.code()).to_owned()
}

fn folder(input: &Input<'_>, key: String, label: &str, count: usize, rows: &mut Vec<Row>) -> bool {
    fold(input, key, label, count, 0, rows)
}

fn fold(
    input: &Input<'_>,
    key: String,
    label: &str,
    count: usize,
    level: u8,
    rows: &mut Vec<Row>,
) -> bool {
    let expanded = !input.collapsed.contains(&key);
    rows.push(Row::new(
        RowKind::Folder { key, expanded },
        label,
        count.to_string(),
        level,
    ));
    expanded
}

fn is_instrument(entry: &CatalogEntry) -> bool {
    entry.kind == PluginKind::Instrument
}

fn is_effect(entry: &CatalogEntry) -> bool {
    entry.kind == PluginKind::Effect
}

fn is_midi_effect(entry: &CatalogEntry) -> bool {
    entry.kind == PluginKind::MidiEffect
}

fn in_category(entry: &CatalogEntry, category: EffectCategory) -> bool {
    is_effect(entry) && entry.category.unwrap_or(EffectCategory::Other) == category
}

fn ordered<'a>(entries: impl Iterator<Item = &'a CatalogEntry>) -> Vec<&'a CatalogEntry> {
    let mut entries: Vec<_> = entries.collect();
    entries.sort_by_key(|entry| !requires_bundled(&entry.plugin));
    entries
}

fn separator(rows: &mut Vec<Row>, level: u8) {
    rows.push(Row::new(RowKind::Separator, "", "", level));
}

fn append_plugins(
    lang: Lang,
    input: &Input<'_>,
    entries: Vec<&CatalogEntry>,
    level: u8,
    rows: &mut Vec<Row>,
) {
    let boundary = entries.partition_point(|entry| requires_bundled(&entry.plugin));
    for (index, entry) in entries.into_iter().enumerate() {
        if index == boundary && boundary > 0 {
            separator(rows, level);
        }
        let mut row = plugin_row(lang, input, entry, level);
        if !input.query.trim().is_empty()
            && let Some(category) = entry
                .category
                .map(|category| category_label(lang, category))
            && category
                .to_lowercase()
                .contains(&input.query.trim().to_lowercase())
        {
            row.suffix = Some(category.to_owned());
        }
        rows.push(row);
    }
}

fn browse(lang: Lang, input: &Input<'_>) -> Vec<Row> {
    let entries = input.catalog.entries();
    let all = input.segment == BrowserSegment::All;
    let mut rows = Vec::new();
    if all || input.segment == BrowserSegment::Instruments {
        let members = ordered(entries.iter().filter(|entry| is_instrument(entry)));
        if !members.is_empty()
            && folder(
                input,
                "instruments".into(),
                lang.browser_instruments(),
                members.len(),
                &mut rows,
            )
        {
            append_plugins(lang, input, members, 1, &mut rows);
        }
    }
    if all || input.segment == BrowserSegment::Effects {
        effects(lang, input, entries, &mut rows);
        let midi = ordered(entries.iter().filter(|entry| is_midi_effect(entry)));
        if !midi.is_empty()
            && folder(
                input,
                section::MIDI_EFFECTS.into(),
                lang.browser_midi_effects(),
                midi.len(),
                &mut rows,
            )
        {
            append_plugins(lang, input, midi, 1, &mut rows);
        }
    }
    if all || input.segment == BrowserSegment::Presets {
        presets(lang, input, &mut rows);
    }
    rows
}

fn effects(lang: Lang, input: &Input<'_>, entries: &[CatalogEntry], rows: &mut Vec<Row>) {
    let count = entries.iter().filter(|entry| is_effect(entry)).count();
    if count == 0
        || !folder(
            input,
            section::EFFECTS.into(),
            lang.browser_effects(),
            count,
            rows,
        )
    {
        return;
    }
    for category in CATEGORIES {
        let members = ordered(entries.iter().filter(|entry| in_category(entry, category)));
        if members.is_empty() {
            continue;
        }
        let label = category_label(lang, category);
        let key = folder_key(section::EFFECTS, category_id(category));
        if fold(input, key, label, members.len(), 1, rows) {
            append_plugins(lang, input, members, 2, rows);
        }
    }
}

fn preset_key(entry: &CatalogEntry, category: Option<&str>) -> String {
    let plugin = &entry.plugin;
    let provider = format!(
        "{:?}:{}:{}",
        plugin.format,
        requires_bundled(plugin),
        plugin.id
    );
    let key = folder_key(section::PRESETS, &provider);
    category.map_or_else(|| key.clone(), |category| folder_key(&key, category))
}

fn listed_presets(entry: &CatalogEntry) -> impl Iterator<Item = &ClapPreset> {
    entry.clap_presets.iter().filter(|preset| {
        !preset.name.eq_ignore_ascii_case("init")
            && !preset
                .category()
                .is_some_and(|category| category.eq_ignore_ascii_case("init"))
            && !preset
                .source
                .load_key
                .as_deref()
                .is_some_and(|key| key.eq_ignore_ascii_case(b"init"))
    })
}

fn preset_row(
    lang: Lang,
    input: &Input<'_>,
    entry: &CatalogEntry,
    preset: &ClapPreset,
    level: u8,
    flat: bool,
) -> Row {
    let device_name = entry_name(lang, entry);
    let mut row = Row::new(
        RowKind::Preset {
            plugin: entry.plugin.clone(),
            source: preset.source.clone(),
            favorite: input
                .favorites
                .contains_preset(&entry.plugin, &preset.source),
            device_name: device_name.clone(),
        },
        preset.display_name(lang.code()),
        "",
        level,
    );
    if flat {
        row.suffix = Some(preset.category().map_or_else(
            || device_name.clone(),
            |category| {
                lang.browser_preset_context(
                    &device_name,
                    komponist_i18n::preset_category_text(lang, category),
                )
            },
        ));
    }
    row
}

fn presets(lang: Lang, input: &Input<'_>, rows: &mut Vec<Row>) {
    let providers = ordered(
        input
            .catalog
            .preset_entries()
            .filter(|entry| listed_presets(entry).next().is_some()),
    );
    let count = providers
        .iter()
        .flat_map(|entry| listed_presets(entry))
        .count();
    if count == 0
        || !folder(
            input,
            section::PRESETS.into(),
            lang.browser_presets(),
            count,
            rows,
        )
    {
        return;
    }
    let boundary = providers.partition_point(|entry| requires_bundled(&entry.plugin));
    for (index, entry) in providers.into_iter().enumerate() {
        if index == boundary && boundary > 0 {
            separator(rows, 1);
        }
        let members: Vec<_> = listed_presets(entry).collect();
        if !fold(
            input,
            preset_key(entry, None),
            &entry_name(lang, entry),
            members.len(),
            1,
            rows,
        ) {
            continue;
        }
        let mut categories = Vec::new();
        for preset in &members {
            let category = preset.category();
            if !categories.contains(&category) {
                categories.push(category);
            }
        }
        for category in categories {
            let matching = || {
                members
                    .iter()
                    .copied()
                    .filter(|preset| preset.category() == category)
            };
            let level = if let Some(category) = category {
                let label = komponist_i18n::preset_category_text(lang, category);
                if !fold(
                    input,
                    preset_key(entry, Some(category)),
                    label,
                    matching().count(),
                    2,
                    rows,
                ) {
                    continue;
                }
                3
            } else {
                2
            };
            rows.extend(
                matching().map(|preset| preset_row(lang, input, entry, preset, level, false)),
            );
        }
    }
}

fn push_or_empty(rows: &mut Vec<Row>, items: Vec<Row>, empty: &str, level: u8) {
    if items.is_empty() {
        rows.push(Row::plain(empty, level));
    } else {
        rows.extend(items.into_iter().map(|r| Row { level, ..r }));
    }
}

/// The named takes of the project whose text contains `query` (lower case), in track order.
fn takes(project: &Project, query: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for track in &project.tracks {
        for clip in &track.clips {
            let ClipContent::Midi(midi) = &clip.content else {
                continue;
            };
            for (index, take) in midi.takes.iter().enumerate() {
                if take.name.is_empty() {
                    continue;
                }
                let name = take_row_name(&take.name, &track.name);
                if name.to_lowercase().contains(query) {
                    rows.push(Row::new(
                        RowKind::Take {
                            clip: clip.id,
                            take: index,
                        },
                        name,
                        MIDI_TAG,
                        0,
                    ));
                }
            }
        }
    }
    rows
}

fn files(lang: Lang, input: &Input<'_>, query: &str, project_dir: Option<&Path>) -> Vec<Row> {
    let query = &query.to_lowercase();
    let mut rows = Vec::new();
    let audio = super::files::project_audio_rows(input.project, project_dir, lang, query);
    if folder(
        input,
        "project-audio".to_owned(),
        lang.browser_project_audio(),
        audio.len(),
        &mut rows,
    ) {
        push_or_empty(&mut rows, audio, lang.browser_no_project_audio(), 0);
    }
    rows.push(Row::section(lang.browser_takes()));
    push_or_empty(
        &mut rows,
        takes(input.project, query),
        lang.browser_no_takes(),
        0,
    );
    rows.push(Row::section(lang.browser_exports()));
    push_or_empty(
        &mut rows,
        exports(input, query),
        lang.browser_no_exports(),
        0,
    );
    rows
}

/// The exports whose name contains `query` (lower case), oldest first.
fn exports(input: &Input<'_>, query: &str) -> Vec<Row> {
    input
        .exports
        .iter()
        .filter_map(|path| {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            name.to_lowercase().contains(query).then(|| {
                Row::new(
                    RowKind::AudioFile {
                        path: path.clone(),
                        file: None,
                    },
                    name,
                    EXPORT_TAG,
                    0,
                )
            })
        })
        .collect()
}

fn matching_entries<'a>(lang: Lang, catalog: &'a Catalog, query: &str) -> Vec<&'a CatalogEntry> {
    let lower = query.to_lowercase();
    let found = catalog.search(query);
    let mut matches = ordered(catalog.entries().iter().filter(|entry| {
        lower.is_empty()
            || found.iter().any(|hit| hit.plugin == entry.plugin)
            || entry_name(lang, entry).to_lowercase().contains(&lower)
            || entry
                .category
                .map(|cat| category_label(lang, cat))
                .is_some_and(|cat| cat.to_lowercase().contains(&lower))
    }));
    if lower.chars().nth(1).is_some() {
        matches.sort_by_cached_key(|entry| {
            (
                !requires_bundled(&entry.plugin),
                !entry_name(lang, entry).to_lowercase().starts_with(&lower),
            )
        });
    }
    matches
}

fn search(
    lang: Lang,
    input: &Input<'_>,
    query: &str,
    starred: bool,
    project_dir: Option<&Path>,
) -> Vec<Row> {
    let all = input.segment == BrowserSegment::All;
    let mut rows = Vec::new();
    let hits = matching_entries(lang, input.catalog, query);
    for (segment, label, matches_kind) in [
        (
            BrowserSegment::Instruments,
            lang.browser_instruments(),
            is_instrument as fn(&CatalogEntry) -> bool,
        ),
        (BrowserSegment::Effects, lang.browser_effects(), |entry| {
            is_effect(entry) || is_midi_effect(entry)
        }),
    ] {
        if all || segment == input.segment {
            let members: Vec<_> = hits
                .iter()
                .copied()
                .filter(|entry| {
                    matches_kind(entry) && (!starred || input.favorites.contains(&entry.plugin))
                })
                .collect();
            if !members.is_empty() {
                rows.push(Row::section(label));
                append_plugins(lang, input, members, 0, &mut rows);
            }
        }
    }
    if all || input.segment == BrowserSegment::Presets {
        let lower = query.to_lowercase();
        let mut matching = Vec::new();
        let mut previous_bundled = true;
        for entry in ordered(input.catalog.preset_entries()) {
            for preset in listed_presets(entry) {
                if starred
                    && !input
                        .favorites
                        .contains_preset(&entry.plugin, &preset.source)
                {
                    continue;
                }
                let category = preset.category().unwrap_or_default();
                if [
                    preset.display_name(lang.code()),
                    &preset.name,
                    category,
                    komponist_i18n::preset_category_text(lang, category),
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&lower))
                {
                    let bundled = requires_bundled(&entry.plugin);
                    if !bundled && previous_bundled && !matching.is_empty() {
                        separator(&mut matching, 0);
                    }
                    previous_bundled = bundled;
                    matching.push(preset_row(lang, input, entry, preset, 0, true));
                }
            }
        }
        if !matching.is_empty() {
            rows.push(Row::section(lang.browser_presets()));
            rows.extend(matching);
        }
    }
    if all && !starred && !query.is_empty() {
        let lower = query.to_lowercase();
        let audio = super::files::project_audio_rows(input.project, project_dir, lang, &lower);
        let takes = takes(input.project, &lower);
        let exports = exports(input, &lower);
        if !audio.is_empty() || !takes.is_empty() || !exports.is_empty() {
            rows.push(Row::section(lang.browser_segment_files()));
            rows.extend(audio);
            rows.extend(takes);
            rows.extend(exports);
        }
    }
    rows
}

/// The same plugin order and search in the device-chain picker, with static groups.
pub fn picker_rows(lang: Lang, input: &Input<'_>, effects_only: bool) -> Vec<Row> {
    let matches = matching_entries(lang, input.catalog, input.query.trim());
    let mut rows = Vec::new();
    for (label, kind) in [
        (lang.browser_instruments(), PluginKind::Instrument),
        (lang.browser_effects(), PluginKind::Effect),
        (lang.browser_midi_effects(), PluginKind::MidiEffect),
    ] {
        if effects_only && kind != PluginKind::Effect {
            continue;
        }
        let group: Vec<_> = matches
            .iter()
            .copied()
            .filter(|entry| entry.kind == kind)
            .collect();
        if group.is_empty() {
            continue;
        }
        rows.push(Row::section(label));
        let picker_row = |entry: &CatalogEntry| {
            let mut row = plugin_row(lang, input, entry, 0);
            row.tag = crate::views::catalog_plugin_tag(lang, &entry.plugin).to_owned();
            row
        };
        if kind != PluginKind::Effect || !input.query.trim().is_empty() {
            rows.extend(group.into_iter().map(picker_row));
            continue;
        }
        for category in CATEGORIES {
            let mut members = group
                .iter()
                .copied()
                .filter(|entry| in_category(entry, category))
                .peekable();
            if members.peek().is_some() && category != EffectCategory::Other {
                rows.push(Row::plain(category_label(lang, category), 0));
            }
            rows.extend(members.map(picker_row));
        }
    }
    rows
}

/// The instruments of the catalog for the New Track dialog in Browser order.
pub fn instrument_rows(lang: Lang, input: &Input<'_>) -> Vec<Row> {
    matching_entries(lang, input.catalog, input.query.trim())
        .into_iter()
        .filter(|entry| is_instrument(entry))
        .map(|entry| plugin_row(lang, input, entry, 0))
        .collect()
}

/// The row Enter acts on: the highlighted one, or while searching the first activatable row
/// (S05: the first hit is marked, so typing and Enter add it).
pub fn effective_highlight(rows: &[Row], highlighted: Option<usize>, query: &str) -> Option<usize> {
    match highlighted {
        Some(i) if rows.get(i).is_some_and(Row::selectable) => Some(i),
        _ if !query.trim().is_empty() => rows.iter().position(Row::activatable),
        _ => None,
    }
}

/// The track Enter and double-click act on: the first selected track in display order.
pub fn selected_track(project: &Project, selected: &BTreeSet<TrackId>) -> Option<TrackId> {
    project
        .tracks
        .iter()
        .find(|t| selected.contains(&t.id))
        .map(|t| t.id)
}

/// What a double-click or Enter on `row` does (prototype `brActivate`): an instrument gets a new
/// track; an effect goes onto the selected track and the dock shows its chain (prototype
/// `addEffect`), without a selected track the dispatcher says that effects need one; a preset
/// loads into a matching device on the selected track; a take opens its clip with that take active.
pub fn activate(row: &Row, project: &Project, track: Option<TrackId>) -> Vec<Action> {
    match &row.kind {
        RowKind::Plugin {
            plugin,
            kind: PluginKind::Instrument,
            ..
        } => vec![Action::Plugin(PluginAction::Add {
            plugin: plugin.clone(),
            target: DropTarget::NewTrack { index: None },
        })],
        RowKind::Plugin { plugin, .. } => match track {
            Some(t) => vec![
                Action::Plugin(PluginAction::Add {
                    plugin: plugin.clone(),
                    target: DropTarget::Track(t),
                }),
                Action::Ui(UiAction::SetDockTab(DockTab::Devices)),
            ],
            None => vec![Action::Plugin(PluginAction::Add {
                plugin: plugin.clone(),
                target: DropTarget::NewTrack { index: None },
            })],
        },
        RowKind::Preset { plugin, source, .. } => {
            let existing = track
                .and_then(|track| project.track(track))
                .and_then(|track| {
                    track.channel.devices.iter().find(|device| {
                        device.plugin.format == plugin.format
                            && device.plugin.id == plugin.id
                            && requires_bundled(&device.plugin) == requires_bundled(plugin)
                    })
                });
            vec![Action::Plugin(match existing {
                Some(device) => PluginAction::ApplyClapPreset {
                    device: device.id,
                    source: source.clone(),
                },
                None => PluginAction::AddFromPreset {
                    plugin: plugin.clone(),
                    source: source.clone(),
                    track,
                },
            })]
        }
        RowKind::Take { clip, take } => vec![
            Action::Edit(EditAction::SelectTake {
                clip: *clip,
                take: *take,
            }),
            Action::Ui(UiAction::OpenClip(*clip)),
        ],
        RowKind::Section
        | RowKind::Plain
        | RowKind::Folder { .. }
        | RowKind::Directory(_)
        | RowKind::AudioFile { .. }
        | RowKind::MidiFile(_)
        | RowKind::Separator
        | RowKind::ScanProgress(_)
        | RowKind::ScanFailure(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_bridge_protocol::{PluginDescriptor, PluginFormat as BundleFormat};
    use komponist_i18n::de;
    use komponist_model::fixtures::demo_project;

    fn descriptor(id: &str, name: &str, kind: PluginKind, features: &[&str]) -> PluginDescriptor {
        PluginDescriptor {
            format: BundleFormat::Clap,
            id: id.into(),
            name: name.into(),
            localized: None,
            vendor: "Test".into(),
            version: "1.0".into(),
            kind,
            features: features.iter().map(|f| (*f).into()).collect(),
            bundle: format!("/plugins/{id}.clap").into(),
            sidechain: false,
        }
    }

    /// The scanned plugins of S01/S05.
    fn catalog() -> Catalog {
        let mut c = Catalog::default();
        c.set_scanned(&[
            descriptor(
                "surge",
                "Surge XT",
                PluginKind::Instrument,
                &["synthesizer"],
            ),
            descriptor("eq", "LSP Para EQ x8", PluginKind::Effect, &["equalizer"]),
            descriptor(
                "comp",
                "LSP Compressor",
                PluginKind::Effect,
                &["compressor"],
            ),
            descriptor(
                "hall",
                "Dragonfly Hall Reverb",
                PluginKind::Effect,
                &["reverb"],
            ),
            descriptor(
                "plate",
                "Dragonfly Plate Reverb",
                PluginKind::Effect,
                &["reverb"],
            ),
            descriptor("delay", "LSP Delay", PluginKind::Effect, &["delay"]),
            descriptor("chorus", "TAL-Chorus-LX", PluginKind::Effect, &["chorus"]),
            descriptor("util", "kp-test-fx", PluginKind::Effect, &["utility"]),
        ]);
        c
    }

    fn names_of(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    fn input<'a>(
        catalog: &'a Catalog,
        favorites: &'a Favorites,
        collapsed: &'a BTreeSet<String>,
        project: &'a Project,
        segment: BrowserSegment,
        query: &'a str,
    ) -> Input<'a> {
        Input {
            catalog,
            favorites,
            segment,
            query,
            collapsed,
            project,
            exports: &[],
        }
    }

    #[test]
    fn rows_show_device_labels_in_the_current_language() {
        let mut entry = descriptor("gain", "Test Gain", PluginKind::Effect, &["utility"]);
        entry.localized = Some(komponist_plugin_contract::native_layout::LocalizedPlugin {
            default_locale: "en".into(),
            names: [
                ("en".into(), "Test Gain".into()),
                ("de".into(), "Testverstärker".into()),
            ]
            .into(),
            descriptions: [("en".into(), "Adjust the level".into())].into(),
        });
        let mut catalog = Catalog::default();
        catalog.set_scanned(&[entry]);
        let (favorites, project) = (Favorites::default(), demo_project());
        let collapsed = BTreeSet::new();
        let input = input(
            &catalog,
            &favorites,
            &collapsed,
            &project,
            BrowserSegment::Effects,
            "Testverstärker",
        );
        for (language, expected) in [(Lang::De, "Testverstärker"), (Lang::En, "Test Gain")] {
            let shown = rows(language, &input);
            let row = shown
                .iter()
                .find(|row| matches!(row.kind, RowKind::Plugin { .. }))
                .unwrap();
            assert_eq!(row.name, expected);
            assert_eq!(row.description.as_deref(), Some("Adjust the level"));
        }
    }

    #[test]
    fn all_lists_counted_areas_with_folded_effect_categories() {
        let (c, f, p) = (catalog(), Favorites::default(), demo_project());
        let collapsed: BTreeSet<String> = default_collapsed(&c).into_iter().collect();
        let rows = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::All, ""),
        );
        let areas: Vec<_> = rows
            .iter()
            .filter(|row| row.level == 0 && matches!(row.kind, RowKind::Folder { .. }))
            .map(|row| (row.name.as_str(), row.tag.as_str()))
            .collect();
        assert_eq!(areas, [("Instrumente", "1"), ("Effekte", "7")]);
        assert_eq!(rows[1].name, "Surge XT");
        assert_eq!(rows[1].tag, "CLAP");
        let eq = rows.iter().find(|row| row.name == "EQ und Filter").unwrap();
        assert_eq!(eq.tag, "1");
        assert!(matches!(
            eq.kind,
            RowKind::Folder {
                expanded: false,
                ..
            }
        ));
        assert!(!names_of(&rows).contains(&"Dragonfly Hall Reverb"));
        assert!(!names_of(&rows).contains(&"Takes"));
    }

    #[test]
    fn open_folders_show_their_members_indented() {
        let (c, f, p) = (catalog(), Favorites::default(), demo_project());
        let mut collapsed: BTreeSet<String> = default_collapsed(&c).into_iter().collect();
        collapsed.remove(&folder_key("effects", "reverb-delay"));
        let rows = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::All, ""),
        );
        let i = rows
            .iter()
            .position(|r| r.name == "Hall und Delay")
            .unwrap();
        assert_eq!(
            names_of(&rows[i + 1..i + 4]),
            [
                "Dragonfly Hall Reverb",
                "Dragonfly Plate Reverb",
                "LSP Delay"
            ]
        );
        assert!(rows[i + 1..i + 4].iter().all(|r| r.level == 2));
        assert_eq!(rows[i + 1].tag, "CLAP");
    }

    #[test]
    fn segments_filter() {
        let (c, f, p) = (catalog(), Favorites::default(), demo_project());
        let collapsed = BTreeSet::new();
        let inst = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::Instruments, ""),
        );
        assert!(inst.iter().all(|r| !matches!(
            r.kind,
            RowKind::Plugin {
                kind: PluginKind::Effect,
                ..
            }
        )));
        assert_eq!(inst[0].name, "Instrumente");
        let fx = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::Effects, ""),
        );
        assert_eq!(
            names_of(&fx[..5]),
            [
                "Effekte",
                "EQ und Filter",
                "LSP Para EQ x8",
                "Dynamik",
                "LSP Compressor"
            ]
        );
        assert!(matches!(fx[1].kind, RowKind::Folder { expanded: true, .. }));
        assert!(!fx.iter().any(|r| r.name == de::BROWSER_PRESETS));
        let files = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::Files, ""),
        );
        assert_eq!(
            names_of(&files),
            [
                "Im Projekt",
                "Keine verknüpften Audio-Dateien",
                "Takes",
                "Noch keine Aufnahmen",
                "Exporte",
                "Noch keine Exporte"
            ]
        );
    }

    #[test]
    fn exports_are_listed_with_their_tag_and_filtered() {
        let (c, f, p) = (catalog(), Favorites::default(), demo_project());
        let collapsed = BTreeSet::new();
        let paths = [
            std::path::PathBuf::from("/out/Night Drive.wav"),
            std::path::PathBuf::from("/out/Loop.wav"),
        ];
        let with = |segment, query| {
            rows(
                Lang::De,
                &Input {
                    exports: &paths,
                    ..input(&c, &f, &collapsed, &p, segment, query)
                },
            )
        };
        let files = with(BrowserSegment::Files, "");
        assert_eq!(
            names_of(&files[4..]),
            ["Exporte", "Night Drive.wav", "Loop.wav"]
        );
        assert_eq!(files[5].tag, EXPORT_TAG);
        assert!(matches!(&files[5].kind, RowKind::AudioFile { path, .. } if path == &paths[0]));
        let hits = with(BrowserSegment::Files, "loop");
        assert_eq!(names_of(&hits[4..]), ["Exporte", "Loop.wav"]);
        let all = with(BrowserSegment::All, "loop");
        assert_eq!(names_of(&all), ["Dateien", "Loop.wav"]);
    }

    #[test]
    fn search_flattens_categories_and_omits_empty_groups() {
        let (c, f, p) = (catalog(), Favorites::default(), demo_project());
        let collapsed: BTreeSet<String> = default_collapsed(&c).into_iter().collect();
        let hits = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::Effects, "hall"),
        );
        assert_eq!(
            names_of(&hits),
            [
                "Effekte",
                "Dragonfly Hall Reverb",
                "Dragonfly Plate Reverb",
                "LSP Delay"
            ]
        );
        assert_eq!(hits[2].suffix.as_deref(), Some("Hall und Delay"));
        assert_eq!(effective_highlight(&hits, None, "hall"), Some(1));
        assert_eq!(effective_highlight(&hits, Some(2), "hall"), Some(2));
        assert_eq!(effective_highlight(&hits, Some(0), ""), None);
        assert!(rows_for(&c, &f, &p, BrowserSegment::All, "glocke").is_empty());
    }

    fn rows_for(
        c: &Catalog,
        f: &Favorites,
        p: &Project,
        segment: BrowserSegment,
        q: &str,
    ) -> Vec<Row> {
        let collapsed = BTreeSet::new();
        rows(Lang::De, &input(c, f, &collapsed, p, segment, q))
    }

    #[test]
    fn row_keys_are_unique_within_a_section() {
        let mut c = catalog();
        let mut vst3 = descriptor("surge-vst3", "Surge XT", PluginKind::Instrument, &[]);
        vst3.format = BundleFormat::Vst3;
        let mut descriptors = vec![vst3];
        descriptors.push(descriptor("surge", "Surge XT", PluginKind::Instrument, &[]));
        c.set_scanned(&descriptors);
        let p = demo_project();
        let collapsed = BTreeSet::new();
        let f = Favorites::default();
        let rows = rows(
            Lang::De,
            &input(&c, &f, &collapsed, &p, BrowserSegment::All, ""),
        );
        let mut seen = std::collections::HashSet::new();
        let mut section = String::new();
        for r in &rows {
            if r.kind == RowKind::Section {
                section = r.name.clone();
            }
            assert!(
                seen.insert((section.clone(), r.key())),
                "{section} {}",
                r.name
            );
        }
        assert_eq!(rows.iter().filter(|r| r.name == "Surge XT").count(), 2);
    }

    #[test]
    fn bundled_and_external_clap_rows_with_the_same_id_have_separate_identity() {
        let mut c = Catalog::default();
        c.set_scanned(&[descriptor(
            "org.klang-studio.komponist.hall",
            "Hall",
            PluginKind::Effect,
            &["reverb"],
        )]);
        let external = c.entries().first().unwrap();
        let mut bundled = external.clone();
        bundled.plugin.module = format!("bundled-devices/{}", external.plugin.module).into();
        let mut favorites = Favorites(Vec::new());
        favorites.toggle(&external.plugin);
        let collapsed = BTreeSet::new();
        let project = demo_project();
        let input = input(
            &c,
            &favorites,
            &collapsed,
            &project,
            BrowserSegment::All,
            "",
        );
        let external = plugin_row(Lang::En, &input, external, 0);
        let bundled = plugin_row(Lang::En, &input, &bundled, 0);
        assert_ne!(external.key(), bundled.key());
        assert_ne!(external.tag, bundled.tag);
        assert!(matches!(
            external.kind,
            RowKind::Plugin { favorite: true, .. }
        ));
        assert!(matches!(
            bundled.kind,
            RowKind::Plugin {
                favorite: false,
                ..
            }
        ));
    }

    #[test]
    fn favourites_filter_without_listing_any_device_twice() {
        let (catalog, project) = (catalog(), demo_project());
        let mut favorites = Favorites(Vec::new());
        let hall = catalog
            .entries()
            .iter()
            .find(|entry| entry.plugin.id == "hall")
            .unwrap();
        favorites.toggle(&hall.plugin);
        let collapsed = BTreeSet::new();
        let input = input(
            &catalog,
            &favorites,
            &collapsed,
            &project,
            BrowserSegment::All,
            "",
        );
        let rows = rows(Lang::De, &input);
        assert_eq!(
            rows.iter()
                .filter(|row| row.name == "Dragonfly Hall Reverb")
                .count(),
            1
        );
        let starred = rows_filtered(Lang::De, &input, true, None);
        assert_eq!(names_of(&starred), ["Effekte", "Dragonfly Hall Reverb"]);
        assert!(matches!(
            starred[1].kind,
            RowKind::Plugin { favorite: true, .. }
        ));
    }

    #[test]
    fn activating_rows() {
        let c = catalog();
        let p = demo_project();
        let lead = p.tracks[2].id;
        let entry = |id: &str| c.entries().iter().find(|e| e.plugin.id == id).unwrap();
        let f = Favorites::default();
        let collapsed = BTreeSet::new();
        let i = input(&c, &f, &collapsed, &p, BrowserSegment::All, "");
        let surge = plugin_row(Lang::De, &i, entry("surge"), 0);
        assert_eq!(
            activate(&surge, &p, Some(lead)),
            [Action::Plugin(PluginAction::Add {
                plugin: entry("surge").plugin.clone(),
                target: DropTarget::NewTrack { index: None }
            })]
        );
        let hall = plugin_row(Lang::De, &i, entry("hall"), 0);
        assert_eq!(
            activate(&hall, &p, Some(lead)),
            [
                Action::Plugin(PluginAction::Add {
                    plugin: entry("hall").plugin.clone(),
                    target: DropTarget::Track(lead)
                }),
                Action::Ui(UiAction::SetDockTab(DockTab::Devices)),
            ]
        );
        assert_eq!(
            activate(&hall, &p, None),
            [Action::Plugin(PluginAction::Add {
                plugin: entry("hall").plugin.clone(),
                target: DropTarget::NewTrack { index: None }
            })]
        );
        // Lead plays hexa; Pad plays Surge XT (no hexa there).
        let plugin = p.tracks[2].channel.devices[0].plugin.clone();
        let source = ClapPresetSource {
            location: komponist_plugin_contract::clap_presets::ClapPresetLocation::Plugin,
            load_key: Some(b"test-preset".to_vec()),
        };
        let preset = Row::new(
            RowKind::Preset {
                plugin: plugin.clone(),
                source: source.clone(),
                favorite: false,
                device_name: plugin.name.to_string(),
            },
            "x",
            "",
            1,
        );
        let device = p.tracks[2].channel.devices[0].id;
        assert_eq!(
            activate(&preset, &p, Some(lead)),
            [Action::Plugin(PluginAction::ApplyClapPreset {
                device,
                source: source.clone()
            })]
        );
        for track in [Some(p.tracks[3].id), None] {
            assert_eq!(
                activate(&preset, &p, track),
                [Action::Plugin(PluginAction::AddFromPreset {
                    plugin: plugin.clone(),
                    source: source.clone(),
                    track,
                })]
            );
        }
        let mut sel = BTreeSet::new();
        sel.insert(p.tracks[4].id);
        sel.insert(p.tracks[1].id);
        assert_eq!(selected_track(&p, &sel), Some(p.tracks[1].id));
    }
}
