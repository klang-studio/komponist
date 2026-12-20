use std::ffi::c_char;
use std::sync::Arc;

use clap_sys::host::clap_host;
use clap_sys::version::CLAP_VERSION;
use nice_plug::prelude::*;

use super::*;

unsafe extern "C" fn no_host_extension(_: *const clap_host, _: *const c_char) -> *const c_void {
    ptr::null()
}

static HOST: clap_host = clap_host {
    clap_version: CLAP_VERSION,
    host_data: ptr::null_mut(),
    name: c"SDK test host".as_ptr(),
    vendor: c"klang-studio".as_ptr(),
    url: c"https://github.com/klang-studio/komponist".as_ptr(),
    version: c"1".as_ptr(),
    get_extension: Some(no_host_extension),
    request_restart: None,
    request_process: None,
    request_callback: None,
};

struct Instance(*const clap_plugin);

impl Instance {
    fn new<P: ClapPlugin>() -> Self {
        // Keep the wrapper alive using the reference consumed by the plugin's destroy callback,
        // exactly as the nice-plug CLAP factory does.
        let wrapper = Arc::into_raw(unsafe { Wrapper::<P>::new(&HOST).unwrap() });
        let plugin = unsafe { (*wrapper).clap_plugin.as_ptr() };
        let instance = Self(plugin);
        assert!(unsafe { ((*plugin).init.unwrap())(plugin) });
        instance
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { ((*self.0).destroy.unwrap())(self.0) };
    }
}

#[derive(Default)]
struct TestPlugin<P: Params + Default>(Arc<P>);

impl<P: Params + Default> Plugin for TestPlugin<P> {
    const NAME: &'static str = "Layout test plugin";
    const VENDOR: &'static str = "klang-studio";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = "0";
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[];
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.0.clone()
    }

    fn process(
        &mut self,
        _: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        ProcessStatus::Normal
    }
}

impl<P: Params + Default> ClapPlugin for TestPlugin<P> {
    const CLAP_ID: &'static str = "org.klang-studio.komponist.sdk-test";
    const CLAP_DESCRIPTION: Option<&'static str> = None;
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[];
}

fn bilingual(english: &str, german: &str) -> Labels {
    [("en".into(), english.into()), ("de".into(), german.into())].into()
}

fn panel(cell: Cell) -> Panel {
    Panel {
        default_locale: "en".into(),
        locales: vec!["en".into(), "de".into()],
        grid: DeviceLayout::single(Page {
            name: "Main".into(),
            cols: 4,
            cells: vec![cell],
            dividers: Vec::new(),
        }),
        pages: vec![PageLabels {
            key: "main".into(),
            labels: bilingual("Main", "Hauptseite"),
        }],
        parameter_labels: BTreeMap::new(),
        choice_labels: BTreeMap::new(),
        ..Panel::default()
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Clean,
    Drive,
    Warm,
    Bright,
    Dark,
    Soft,
    Hard,
}

#[derive(Params)]
struct ChoiceParams {
    #[id = "mode"]
    mode: EnumParam<Mode>,
    #[id = "count"]
    count: IntParam,
    #[id = "plain"]
    plain: FloatParam,
}

impl Default for ChoiceParams {
    fn default() -> Self {
        Self {
            mode: EnumParam::new("Mode", Mode::Soft),
            count: IntParam::new("Count", 0, IntRange::Linear { min: 0, max: 1 }),
            plain: FloatParam::new("Plain", 0.375, FloatRange::Linear { min: 0.0, max: 1.0 }),
        }
    }
}

impl NativeClapLayout for TestPlugin<ChoiceParams> {
    fn panel() -> Panel {
        let id = ParamId::new("mode");
        let mut panel = panel(Cell::half(
            0,
            0,
            2,
            Half::Top,
            WidgetKind::Segment,
            CellParam::Id(id.clone()),
        ));
        panel.choice_labels.insert(
            id,
            vec![
                bilingual("Clean", "Klar"),
                bilingual("Drive", "Verzerrt"),
                bilingual("Warm", "Warm"),
                bilingual("Bright", "Hell"),
                bilingual("Dark", "Dunkel"),
                bilingual("Soft", "Weich"),
                bilingual("Hard", "Hart"),
            ],
        );
        panel
    }
}

#[test]
fn slider_coverage_uses_every_option_and_only_attached_row_controls() {
    let mut panel = panel(Cell::span(
        0,
        0,
        4,
        2,
        WidgetKind::SliderList,
        CellParam::None,
    ));
    panel.slider_lists.insert(
        (0, 0),
        SliderList {
            tabs: Some(SliderTabs {
                key: "controls",
                labels: bilingual("Controls", "Regler"),
                options: vec![bilingual("One", "Eins"), bilingual("Two", "Zwei")],
            }),
            sections: vec![
                vec![SliderSection {
                    rows: vec![SliderRow::new("plain")],
                    ..SliderSection::default()
                }],
                vec![SliderSection {
                    rows: vec![SliderRow {
                        shown_when: Some((ParamId::new("mode"), 0.0, 0.0)),
                        ..SliderRow::new("count")
                    }],
                    ..SliderSection::default()
                }],
            ],
            ..SliderList::default()
        },
    );
    panel.slider_lists.insert(
        (0, 1),
        SliderList {
            sections: vec![vec![SliderSection {
                rows: vec![SliderRow::new("orphan")],
                ..SliderSection::default()
            }]],
            ..SliderList::default()
        },
    );
    assert_eq!(
        panel
            .slider_row_parameters()
            .map(ParamId::as_str)
            .collect::<Vec<_>>(),
        ["plain", "count"],
    );
    panel.slider_lists.get_mut(&(0, 0)).unwrap().sections[1][0]
        .rows
        .clear();
    assert_eq!(
        panel
            .slider_row_parameters()
            .map(ParamId::as_str)
            .collect::<Vec<_>>(),
        ["plain"],
    );
}

#[test]
fn pad_bank_pages_include_the_overview_in_the_shared_limit() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let compile = |panel: &Panel| {
        // SAFETY: Instance keeps this initialized wrapper for P live on the calling thread.
        unsafe { super::compile::<P>(instance.0, panel) }
    };
    let mut panel = panel(Cell::knob(0, 0, ParamId::new("plain")));
    let max = PageLimit::PadBank.max_pages();
    panel.grid.pages.resize(max, panel.grid.pages[0].clone());
    for i in 1..max {
        panel.pages.push(PageLabels {
            key: format!("pad_{i}"),
            labels: bilingual("Pad", "Pad"),
        });
    }
    assert_eq!(
        compile(&panel).unwrap_err().to_string(),
        format!("{max} pages (at most {})", PageLimit::Standard.max_pages()),
    );

    let pad = |i| Pad {
        note: 36 + i as u8,
        asset_slot: None,
        name: Some(bilingual("Pad", "Pad")),
        note_name: None,
        articulations: Vec::new(),
    };
    panel.pad_bank = Some(PadBank {
        pads: (0..max - 1).map(pad).collect(),
        presentation: PadPresentation::Tabs,
        overview: true,
        activity_tap: None,
        follow_param: None,
    });
    let wire = compile(&panel).unwrap();
    let layout = NativeLayout::parse(&wire).unwrap();
    assert_eq!(layout.pages.len(), max);
    assert_eq!(layout.pad_bank.unwrap().pads.len(), max - 1);

    // One more pad needs its own page. With the overview this exceeds the shared limit.
    panel.pad_bank.as_mut().unwrap().pads.push(pad(max - 1));
    panel.grid.pages.push(panel.grid.pages[0].clone());
    panel.pages.push(PageLabels {
        key: "last".into(),
        labels: bilingual("Pad", "Pad"),
    });
    assert_eq!(
        compile(&panel).unwrap_err().to_string(),
        format!("{} pages (at most {max})", max + 1),
    );

    // Removing the overview makes room for all sixteen pads.
    panel.pad_bank.as_mut().unwrap().overview = false;
    panel.grid.pages.remove(0);
    panel.pages.remove(0);
    let wire = compile(&panel).unwrap();
    let layout = NativeLayout::parse(&wire).unwrap();
    assert_eq!(layout.pages.len(), max);
    assert_eq!(layout.pad_bank.unwrap().pads.len(), max);
}

#[test]
fn six_numeric_options_publish_shared_column_and_segment_selectors() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let select = || CellParam::Select {
        key: "op",
        count: 6,
    };
    let mut panel = panel(Cell::span(0, 0, 6, 3, WidgetKind::ColumnSelect, select()));
    panel.grid.pages[0].cols = 6;
    panel.grid.pages[0]
        .cells
        .push(Cell::knob(0, 0, ParamId::new("plain")));
    panel.grid.pages.push(Page {
        name: "Envelopes".into(),
        cols: 6,
        cells: vec![Cell::half(
            0,
            0,
            6,
            Half::Top,
            WidgetKind::Segment,
            select(),
        )],
        dividers: Vec::new(),
    });
    panel.pages.push(PageLabels {
        key: "env".into(),
        labels: bilingual("Envelopes", "Hüllkurven"),
    });
    panel
        .parameter_labels
        .insert(ParamId::new("op"), bilingual("Operator", "Operator"));
    let panel = Panel {
        graph_labels: Default::default(),
        canvases: Default::default(),
        reduction_taps: Default::default(),
        pad_bank: None,
        headings: Default::default(),
        parameter_display: Default::default(),
        full_band_choice_labels: Default::default(),
        ..panel
    };
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value["required_capabilities"],
        json!([CAP_CELL_SELECTIONS, CAP_PANEL_SELECTIONS])
    );
    let columns = &value["pages"][0]["cells"][0];
    let segment = &value["pages"][1]["cells"][0];
    assert_eq!(columns["widget"], "column_selector");
    assert_eq!(segment["widget"], "selector");
    assert_eq!(columns["selector"], segment["selector"]);
    assert_eq!(columns["selector"]["shared"], true);
    assert_eq!(columns["selector"]["options"][5]["en"], "6");
}

#[test]
fn a_parameter_grid_publishes_its_cells_and_compact_texts_and_shares_the_selector_it_selects() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let grid = GridBinding {
        label: "Routing · {0}".into(),
        title_param: Some(ParamId::new("mode")),
        rows: vec!["Op 1".into(), "Op 2".into()],
        columns: vec![
            GridColumn {
                label: "→1".into(),
                name: Some("Op 1".into()),
            },
            GridColumn {
                label: "OUT".into(),
                name: None,
            },
        ],
        kinds: vec![
            GridKind {
                name: "{row} → {column}".into(),
                mark: None,
                neutral: false,
            },
            GridKind {
                name: "{row} audible".into(),
                mark: Some("FB".into()),
                neutral: true,
            },
        ],
        cells: vec![
            vec![
                None,
                Some(GridCell {
                    param: ParamId::new("count"),
                    kind: 1,
                }),
            ],
            vec![
                Some(GridCell {
                    param: ParamId::new("plain"),
                    kind: 0,
                }),
                None,
            ],
        ],
        select: Some("op".into()),
    };
    let mut panel = panel(Cell::span(
        0,
        0,
        3,
        3,
        WidgetKind::ParamGrid,
        CellParam::Grid(grid),
    ));
    panel.grid.pages[0].cols = 6;
    // The only selector of its key: the grid makes it shared.
    panel.grid.pages[0].cells.push(Cell::half(
        3,
        0,
        2,
        Half::Top,
        WidgetKind::Segment,
        CellParam::Select {
            key: "op",
            count: 2,
        },
    ));
    panel.grid_labels.insert(
        (0, 0),
        GridLabels {
            label: bilingual("Routing · {0}", "Routing · {0}"),
            rows: vec![bilingual("Op 1", "Op 1"), bilingual("Op 2", "Op 2")],
            columns: vec![bilingual("→1", "→1"), bilingual("OUT", "OUT")],
            column_names: vec![Some(bilingual("Op 1", "Op 1")), None],
            kinds: vec![
                bilingual("{row} → {column}", "{row} → {column}"),
                bilingual("{row} audible", "{row} hörbar"),
            ],
            marks: vec![None, Some(bilingual("FB", "FB"))],
        },
    );
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    let capabilities = value["required_capabilities"].as_array().unwrap();
    assert!(
        capabilities.contains(&json!(CAP_PARAM_GRIDS)),
        "{capabilities:?}"
    );
    assert!(
        capabilities.contains(&json!(CAP_PANEL_SELECTIONS)),
        "{capabilities:?}"
    );
    let ids = value["author_ids"].as_object().unwrap();
    let wire = |author: &str| ids[author].clone();
    let cell = &value["pages"][0]["cells"][0];
    assert_eq!(cell["widget"], "param_grid");
    let wire_grid = &cell["param_grid"];
    assert_eq!(
        wire_grid["cells"],
        json!([[null, [wire("count"), 1]], [[wire("plain"), 0], null]])
    );
    assert_eq!(wire_grid["title_param"], wire("mode"));
    assert_eq!(wire_grid["selects"], "op");
    // A text that reads the same in German is given once.
    assert_eq!(wire_grid["row_labels"][1], json!({"en": "Op 2"}));
    assert_eq!(
        wire_grid["kinds"][1]["names"],
        json!({"en": "{row} audible", "de": "{row} hörbar"})
    );
    assert_eq!(wire_grid["kinds"][1]["tone"], "neutral");
    assert!(wire_grid["kinds"][0].get("tone").is_none());
    assert!(wire_grid["columns"][1].get("names").is_none());
    assert_eq!(value["pages"][0]["cells"][1]["selector"]["shared"], true);
}

#[test]
fn a_named_choice_that_a_parameter_grid_selects_is_shared() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let cell = |param: &str| {
        Some(GridCell {
            param: ParamId::new(param),
            kind: 0,
        })
    };
    let grid = GridBinding {
        label: "Routing".into(),
        title_param: None,
        rows: vec!["A".into(), "B".into()],
        columns: vec![GridColumn {
            label: "OUT".into(),
            name: None,
        }],
        kinds: vec![GridKind {
            name: "{row} out".into(),
            mark: None,
            neutral: false,
        }],
        cells: vec![vec![cell("plain")], vec![cell("count")]],
        select: Some("v".into()),
    };
    let mut panel = panel(Cell::span(
        0,
        0,
        3,
        3,
        WidgetKind::ParamGrid,
        CellParam::Grid(grid),
    ));
    panel.grid.pages[0].cols = 6;
    panel.grid.pages[0].cells.push(Cell::half(
        3,
        0,
        2,
        Half::Top,
        WidgetKind::Segment,
        CellParam::Choice {
            key: "v",
            label: "View",
            options: vec![("a", "A"), ("b", "B")],
            headings: Vec::new(),
            mirrors: None,
        },
    ));
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["pages"][0]["cells"][0]["param_grid"]["selects"], "v");
    assert_eq!(value["pages"][0]["cells"][1]["selector"]["shared"], true);
}

#[test]
fn a_per_value_control_follows_a_parameter_also_under_a_selection() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let per_value = |col, follows: &str, ids: &[Option<&str>]| {
        Cell::span(
            col,
            1,
            1,
            1,
            WidgetKind::Knob,
            CellParam::PerValue {
                follows: follows.into(),
                ids: ids.iter().map(|id| id.map(str::to_owned)).collect(),
            },
        )
    };
    // The plain knob only while the count is 0; under the view switch the knob edits the
    // plain value or the count while the mode is its first choice.
    let mut panel = panel(per_value(0, "count", &[Some("plain"), None]));
    panel.grid.pages[0].cells.extend([
        Cell::half(
            0,
            0,
            2,
            Half::Top,
            WidgetKind::Segment,
            CellParam::Choice {
                key: "v",
                label: "View",
                options: vec![("plain", "Plain"), ("count", "Count")],
                headings: Vec::new(),
                mirrors: None,
            },
        ),
        per_value(
            1,
            "mode",
            &[Some("{v}"), None, None, None, None, None, None],
        ),
    ]);
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    let capabilities = value["required_capabilities"].as_array().unwrap();
    for capability in [CAP_CONDITIONAL_CONTROLS, CAP_CELL_SELECTIONS] {
        assert!(capabilities.contains(&json!(capability)), "{capability}");
    }
    let ids = &value["author_ids"];
    let cells = &value["pages"][0]["cells"];
    let fixed = &cells[0];
    assert_eq!(fixed.get("follows"), None);
    assert_eq!(
        fixed["value_variants"],
        json!([{"param_id": ids["count"], "variants": [{"param_id": ids["plain"]}, null]}])
    );
    let selected = &cells[2];
    assert_eq!(selected["follows"], "v");
    let entries = selected["value_variants"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for (entry, id) in entries.iter().zip(["plain", "count"]) {
        assert_eq!(entry["param_id"], ids["mode"]);
        assert_eq!(entry["variants"][0]["param_id"], ids[id]);
        assert_eq!(entry["variants"].as_array().unwrap().len(), 7);
    }
    // A per-value control has no fixed bindings.
    panel.grid.pages[0].cells[0].disabled_by = Some(ParamId::new("count"));
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &panel) }.is_err());
}

/// #471: card labels go to the cell whose parameters share them, else to each binding; the
/// bindings keep the parameters' names, compacted to the default locale where the languages
/// agree.
#[test]
fn card_labels_shorten_a_cell_and_leave_the_parameter_names_to_its_bindings() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let mut panel = panel(Cell::half(
        0,
        0,
        2,
        Half::Top,
        WidgetKind::Segment,
        CellParam::Choice {
            key: "v",
            label: "View",
            options: vec![("plain", "Plain"), ("count", "Count")],
            headings: Vec::new(),
            mirrors: None,
        },
    ));
    panel.grid.pages[0].cells.push(Cell::span(
        0,
        1,
        1,
        1,
        WidgetKind::Knob,
        CellParam::Template("{v}".into()),
    ));
    panel
        .parameter_labels
        .insert(ParamId::new("plain"), bilingual("Plain level", "Pegel"));
    panel
        .parameter_labels
        .insert(ParamId::new("count"), bilingual("Count", "Count"));
    for id in ["plain", "count"] {
        panel
            .card_labels
            .insert(ParamId::new(id), bilingual("Value", "Wert"));
    }
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    let knob = &value["pages"][0]["cells"][1];
    assert_eq!(knob["card_labels"], json!({"en": "Value", "de": "Wert"}));
    assert_eq!(
        knob["variants"][0]["labels"],
        json!({"en": "Plain level", "de": "Pegel"})
    );
    assert_eq!(knob["variants"][1]["labels"], json!({"en": "Count"}));

    // Parameters with different card labels carry them on their bindings; one without shows
    // its name.
    let mut partial = Panel {
        card_labels: [(ParamId::new("plain"), bilingual("Level", "Pegel"))].into(),
        ..panel
    };
    // SAFETY: As above.
    let bytes = unsafe { compile::<P>(instance.0, &partial) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    let knob = &value["pages"][0]["cells"][1];
    assert_eq!(knob.get("card_labels"), None);
    assert_eq!(
        knob["variants"][0]["card_labels"],
        json!({"en": "Level", "de": "Pegel"})
    );
    assert_eq!(knob["variants"][1].get("card_labels"), None);
    // Every card label belongs to a control.
    partial.card_labels = [(ParamId::new("mode"), bilingual("Mode", "Modus"))].into();
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &partial) }.is_err());
}

#[test]
fn a_choice_dropdown_publishes_its_headings_its_link_and_graph_names_per_option() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let mut panel = panel(Cell::span(
        0,
        0,
        2,
        3,
        WidgetKind::ColumnSelect,
        CellParam::Select {
            key: "op",
            count: 2,
        },
    ));
    panel.grid.pages[0].cols = 4;
    panel.grid.pages[0]
        .cells
        .push(Cell::knob(0, 0, ParamId::new("plain")));
    panel.grid.pages.push(Page {
        name: "Envelopes".into(),
        cols: 4,
        cells: vec![
            Cell::half(
                0,
                0,
                3,
                Half::Top,
                WidgetKind::Dropdown,
                CellParam::Choice {
                    key: "env",
                    label: "Envelope",
                    options: vec![("plain", "Op 1"), ("count", "Op 2"), ("mode", "Mod 1")],
                    headings: vec![(0, "Operators"), (2, "Modulation")],
                    mirrors: Some("op"),
                },
            ),
            Cell::graph(
                0,
                1,
                2,
                2,
                GraphBinding::new(GraphConfig::Envelope).bind("attack", "{env}"),
            ),
        ],
        dividers: Vec::new(),
    });
    panel.pages.push(PageLabels {
        key: "env".into(),
        labels: bilingual("Envelopes", "Hüllkurven"),
    });
    panel.option_heading_labels.insert(
        ParamId::new("env"),
        vec![
            bilingual("Operators", "Operatoren"),
            bilingual("Modulation", "Modulation"),
        ],
    );
    let name = |n: &str| bilingual(n, n);
    panel.graph_labels.insert(
        (1, 1),
        GraphLabels {
            name: name("{selection}"),
            description: name("Envelope"),
            hide_title: false,
            asset_slot: None,
            waveform_markers: false,
            waveform_toolbar: false,
            waveform_slice_controls: None,
            audition_note: None,
            trim_unit: None,
            title_params: Vec::new(),
            signal_taps: BTreeMap::new(),
        },
    );
    let names = vec![name("Op 1 · Amp"), name("Op 2 · Amp"), name("Mod 1 · Env")];
    panel.graph_variant_names.insert((1, 1), names);
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value["required_capabilities"],
        json!([CAP_CELL_SELECTIONS, CAP_PANEL_SELECTIONS])
    );
    let dropdown = &value["pages"][1]["cells"][0];
    assert_eq!(dropdown["widget"], "dropdown_selector");
    assert_eq!(dropdown["selector"]["linked"], "op");
    assert_eq!(
        dropdown["selector"]["option_headings"],
        json!([
            {"before": 0, "labels": {"en": "Operators", "de": "Operatoren"}},
            {"before": 2, "labels": {"en": "Modulation", "de": "Modulation"}},
        ])
    );
    let variants = &value["pages"][1]["cells"][1]["graph"]["variants"];
    assert_eq!(variants[2]["name"]["en"], "Mod 1 · Env");
    // One name per option.
    panel
        .graph_variant_names
        .insert((1, 1), vec![name("Op 1"), name("Op 2")]);
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &panel) }.is_err());
}

#[test]
fn a_tab_bank_publishes_sample_less_pads_their_articulations_and_an_overview() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let knob = Cell::knob(0, 0, ParamId::new("plain"));
    let page = |name: &str| Page {
        name: name.into(),
        cols: 2,
        cells: vec![knob.clone()],
        dividers: Vec::new(),
    };
    let mut panel = panel(knob.clone());
    panel.grid.pages = vec![page("Kit"), page("Kick"), page("Snare")];
    panel.pages = [
        ("kit", "Kit", "Kit"),
        ("kick", "Kick", "Bassdrum"),
        ("snare", "Snare", "Snare"),
    ]
    .into_iter()
    .map(|(key, en, de)| PageLabels {
        key: key.into(),
        labels: bilingual(en, de),
    })
    .collect();
    let pad = |note, en, de| Pad {
        note,
        asset_slot: None,
        name: Some(bilingual(en, de)),
        note_name: None,
        articulations: Vec::new(),
    };
    let mut snare = pad(38, "Snare", "Snare");
    snare.note_name = Some(bilingual("Snare head", "Snarefell"));
    snare.articulations.push(PadNote {
        note: 40,
        name: bilingual("Rimshot", "Rimshot"),
        default_row: true,
    });
    panel.pad_bank = Some(PadBank {
        pads: vec![pad(36, "Kick", "Bassdrum"), snare],
        presentation: PadPresentation::Tabs,
        overview: true,
        activity_tap: Some("pads".into()),
        follow_param: None,
    });
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(document["required_capabilities"], json!([CAP_PAD_BANK]));
    assert_eq!(
        document["pad_bank"],
        json!({
            "presentation": "tabs", "overview": true, "activity_tap": "pads",
            "pads": [
                {"note": 36, "name": {"en": "Kick", "de": "Bassdrum"}},
                {"note": 38, "name": {"en": "Snare", "de": "Snare"},
                 "note_name": {"en": "Snare head", "de": "Snarefell"},
                 "articulations": [{"note": 40, "name": {"en": "Rimshot", "de": "Rimshot"},
                                    "default_row": true}]}
            ]
        })
    );
    let layout = NativeLayout::parse(&bytes).unwrap();
    let bank = layout.pad_bank.as_ref().unwrap();
    assert_eq!(bank.pad_of_note(40), Some(1));
    assert_eq!(bank.pad_of_page(0), None);
    assert!(!layout.has_audio_asset_editor());
}

#[test]
fn parameter_groups_publish_their_live_ids_pages_and_factory_presets() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let page = |name: &str, cells| Page {
        name: name.into(),
        cols: 2,
        cells,
        dividers: Vec::new(),
    };
    let mut panel = panel(Cell::knob(0, 0, ParamId::new("plain")));
    panel.grid.pages = vec![
        page("Kit", vec![Cell::knob(0, 0, ParamId::new("plain"))]),
        page("Kick", vec![Cell::knob(0, 0, ParamId::new("count"))]),
    ];
    panel.pages.push(PageLabels {
        key: "kick".into(),
        labels: bilingual("Kick", "Bassdrum"),
    });
    panel.param_groups = vec![
        ParamGroup {
            key: "kick".into(),
            name: bilingual("Kick", "Bassdrum"),
            params: vec![ParamId::new("count"), ParamId::new("plain")],
            page: Some(1),
        },
        ParamGroup {
            key: "tone".into(),
            name: bilingual("Tone", "Klang"),
            params: vec![ParamId::new("mode")],
            page: None,
        },
    ];
    panel.group_presets = vec![
        GroupPreset {
            group: "kick".into(),
            name: localized(&panel, "Studio"),
            values: Vec::new(),
        },
        GroupPreset {
            group: "kick".into(),
            name: localized(&panel, "Funk"),
            values: vec![(ParamId::new("count"), 1.0), (ParamId::new("plain"), 0.5)],
        },
    ];
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(document["required_capabilities"], json!([CAP_PARAM_GROUPS]));
    let id = |author: &str| unsafe {
        // SAFETY: The instance is the initialized wrapper for P.
        Wrapper::<P>::custom_extension_param_id(instance.0, author).unwrap()
    };
    assert_eq!(
        document["param_groups"],
        json!([
            {"key": "kick", "name": {"en": "Kick", "de": "Bassdrum"},
             "params": [id("count"), id("plain")], "page": 1},
            {"key": "tone", "name": {"en": "Tone", "de": "Klang"}, "params": [id("mode")]}
        ])
    );
    assert_eq!(
        document["group_presets"],
        json!([
            {"group": "kick", "name": {"en": "Studio"}},
            {"group": "kick", "name": {"en": "Funk"},
             "values": [{"param_id": id("count"), "value": 1.0},
                        {"param_id": id("plain"), "value": 0.5}]}
        ])
    );
    let layout = NativeLayout::parse(&bytes).unwrap();
    assert_eq!(layout.param_group_on_page(1).unwrap().key, "kick");
    assert_eq!(layout.group_presets("kick").count(), 2);

    // Presets belong to groups, and their values to the group's parameters.
    let mut orphan = Panel {
        param_groups: Vec::new(),
        ..panel
    };
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &orphan) }.is_err());
    orphan.param_groups = vec![ParamGroup {
        key: "kick".into(),
        name: bilingual("Kick", "Bassdrum"),
        params: vec![ParamId::new("count")],
        page: Some(1),
    }];
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &orphan) }.is_err());
}

#[test]
fn source_fraction_waveforms_declare_the_required_layout_capability() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let panel = panel(Cell::graph(
        0,
        0,
        4,
        2,
        GraphBinding::new(GraphConfig::Waveform).bind("end", "plain"),
    ));
    let panel = Panel {
        graph_labels: [(
            (0, 0),
            GraphLabels {
                name: bilingual("Sample", "Sample"),
                description: bilingual("Linked waveform", "Verknüpfte Wellenform"),
                hide_title: false,
                asset_slot: Some(7),
                waveform_markers: true,
                waveform_toolbar: false,
                waveform_slice_controls: None,
                audition_note: None,
                trim_unit: Some(TrimUnit::SourceFraction),
                title_params: Vec::new(),
                signal_taps: BTreeMap::new(),
            },
        )]
        .into(),
        ..panel
    };
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        document["required_capabilities"],
        json!([CAP_SOURCE_FRACTION_TRIM])
    );
    let layout = NativeLayout::parse(&bytes).unwrap();
    let graph = layout.pages[0].cells[0].graph.as_ref().unwrap();
    assert_eq!(graph.trim_unit, Some(TrimUnit::SourceFraction));
    assert_eq!(graph.asset_slot, Some(7));
    assert!(graph.waveform_markers);
    assert!(!graph.hide_title);
}

#[test]
fn live_enum_ids_and_translations_survive_two_identical_abi_copies() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let plugin = instance.0;
    let params = unsafe { inventory(plugin).unwrap() };
    let mode = unsafe { Wrapper::<P>::custom_extension_param_id(plugin, "mode").unwrap() };
    let count = unsafe { Wrapper::<P>::custom_extension_param_id(plugin, "count").unwrap() };
    let info = |id| params.iter().find(|param| param.id == id).unwrap();
    assert_eq!(info(mode).default, 5.0);
    assert_ne!(info(mode).flags & param_flags::ENUM, 0);
    assert_ne!(info(count).flags & param_flags::STEPPED, 0);
    assert_eq!(info(count).flags & param_flags::ENUM, 0);

    assert!(extension::<P>(c"future.extension/2").is_null());
    let table = unsafe { &*extension::<P>(EXTENSION_ID).cast::<LayoutExtension>() };
    let mut size = 0;
    assert_eq!(
        unsafe { (table.get_layout)(plugin, ptr::null_mut(), 0, &mut size) },
        BUFFER_TOO_SMALL
    );
    let mut first = vec![0; size as usize];
    let mut second = vec![0; size as usize];
    for buffer in [&mut first, &mut second] {
        let mut written = 0;
        assert_eq!(
            unsafe { (table.get_layout)(plugin, buffer.as_mut_ptr(), size, &mut written) },
            OK
        );
        assert_eq!(written, size);
    }
    assert_eq!(first, second);
    let parsed = NativeLayout::parse(&first).unwrap();
    parsed.validate_params(&params).unwrap();
    let cell = &parsed.pages[0].cells[0];
    assert_eq!(cell.param_id, Some(mode));
    let choices = cell.choices.as_ref().unwrap();
    assert_eq!(choices.len(), 7);
    assert_eq!(choices[1].value, 1);
    assert_eq!(parsed.label(&choices[1].labels, "de-DE"), Some("Verzerrt"));
    assert_eq!(parsed.label(&choices[1].labels, "fr"), Some("Drive"));

    let mut integer_segment = P::panel();
    integer_segment.grid.pages[0].cells[0].param = CellParam::Id(ParamId::new("count"));
    integer_segment.choice_labels.remove(&ParamId::new("mode"));
    integer_segment.choice_labels.insert(
        ParamId::new("count"),
        vec![bilingual("Zero", "Null"), bilingual("One", "Eins")],
    );
    assert!(unsafe { compile::<P>(plugin, &integer_segment) }.is_err());
}

#[derive(Params)]
struct CollisionParams {
    #[id = "Aa"]
    first: FloatParam,
    #[id = "BB"]
    second: FloatParam,
}

impl Default for CollisionParams {
    fn default() -> Self {
        let range = FloatRange::Linear { min: 0.0, max: 1.0 };
        Self {
            first: FloatParam::new("First", 0.5, range),
            second: FloatParam::new("Second", 0.5, range),
        }
    }
}

struct DuplicateParams {
    first: FloatParam,
    second: FloatParam,
}

// SAFETY: Both pointers refer to parameters owned by the Params Arc. A hand-written map is needed
// to test duplicate IDs because the derive checks duplicate field IDs at compile time.
unsafe impl Params for DuplicateParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        vec![
            ("same".into(), self.first.as_ptr(), String::new()),
            ("same".into(), self.second.as_ptr(), String::new()),
        ]
    }
}

impl Default for DuplicateParams {
    fn default() -> Self {
        let range = FloatRange::Linear { min: 0.0, max: 1.0 };
        Self {
            first: FloatParam::new("First", 0.5, range),
            second: FloatParam::new("Second", 0.5, range),
        }
    }
}

#[test]
fn wrapper_rejects_colliding_hashes_and_duplicate_author_ids_before_publication() {
    assert!(unsafe { Wrapper::<TestPlugin<CollisionParams>>::new(&HOST) }.is_none());
    assert!(unsafe { Wrapper::<TestPlugin<DuplicateParams>>::new(&HOST) }.is_none());
}

// Both test plugin types publish the same descriptor ID.
nice_export_clap!(TestPlugin<ChoiceParams>, TestPlugin<CollisionParams>);

#[test]
fn duplicate_descriptor_ids_disable_the_factory() {
    use clap_sys::factory::plugin_factory::CLAP_PLUGIN_FACTORY_ID;

    assert!(!clap::init(c"duplicate.clap".as_ptr()));
    assert!(clap::get_factory(CLAP_PLUGIN_FACTORY_ID.as_ptr()).is_null());
}

fn clap_params(instance: &Instance) -> &clap_plugin_params {
    let plugin = instance.0;
    let table = unsafe { ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_PARAMS.as_ptr()) };
    assert!(!table.is_null());
    unsafe { &*table.cast::<clap_plugin_params>() }
}

#[test]
fn stepped_values_roundtrip_exactly_and_the_inventory_rejects_its_end_index() {
    type P = TestPlugin<ChoiceParams>;
    let instance = Instance::new::<P>();
    let plugin = instance.0;
    let table = clap_params(&instance);
    let id =
        |author: &str| unsafe { Wrapper::<P>::custom_extension_param_id(plugin, author) }.unwrap();
    let mode = id("mode");
    let plain = id("plain");
    let mut value = 0.0;
    assert!(unsafe { table.get_value.unwrap()(plugin, mode, &mut value) });
    assert_eq!(value, 5.0);
    assert!(unsafe { table.text_to_value.unwrap()(plugin, mode, c"Soft".as_ptr(), &mut value) });
    assert_eq!(value, 5.0);
    assert!(unsafe { table.get_value.unwrap()(plugin, plain, &mut value) });
    assert_eq!(value, 0.375);
    let count = unsafe { table.count.unwrap()(plugin) };
    let mut info = MaybeUninit::uninit();
    assert!(!unsafe { table.get_info.unwrap()(plugin, count, info.as_mut_ptr()) });
}

#[derive(Default, Enum, Debug, Clone, Copy, PartialEq, Eq)]
enum WhitespaceLabel {
    #[default]
    Valid,
    #[name = "   "]
    Blank,
}

#[derive(Default, Enum, Debug, Clone, Copy, PartialEq, Eq)]
enum LeadingNulLabel {
    #[default]
    Valid,
    #[name = "\0Invisible"]
    LeadingNul,
}

#[derive(Params)]
struct InvalidLabelParams<E: Enum + Default + Eq + Send + Sync + 'static> {
    #[id = "mode"]
    mode: EnumParam<E>,
}

impl<E: Enum + Default + Eq + Send + Sync + 'static> Default for InvalidLabelParams<E> {
    fn default() -> Self {
        Self {
            mode: EnumParam::new("Mode", E::default()),
        }
    }
}

fn assert_rejects_invalid_enum_label<P: ClapPlugin>() {
    let instance = Instance::new::<P>();
    let params = unsafe { inventory(instance.0).unwrap() };
    assert_eq!(params[0].step_count, 1);
    assert_ne!(params[0].flags & param_flags::STEPPED, 0);
    assert_eq!(params[0].flags & param_flags::ENUM, 0);

    let id = ParamId::new("mode");
    let mut panel = panel(Cell::half(
        0,
        0,
        2,
        Half::Top,
        WidgetKind::Dropdown,
        CellParam::Id(id.clone()),
    ));
    panel.choice_labels.insert(
        id,
        vec![bilingual("First", "Erste"), bilingual("Second", "Zweite")],
    );
    assert!(unsafe { compile::<P>(instance.0, &panel) }.is_err());
}

#[test]
fn enum_with_whitespace_only_clap_value_text_is_stepped_only() {
    assert_rejects_invalid_enum_label::<TestPlugin<InvalidLabelParams<WhitespaceLabel>>>();
}

#[test]
fn enum_with_leading_nul_clap_value_text_is_stepped_only() {
    assert_rejects_invalid_enum_label::<TestPlugin<InvalidLabelParams<LeadingNulLabel>>>();
}

mod audio_buffers;
mod transport;

#[derive(Params)]
struct LaneParams {
    #[id = "a_len"]
    a_len: IntParam,
    #[id = "b_len"]
    b_len: IntParam,
    #[id = "a_mode"]
    a_mode: IntParam,
    #[id = "b_mode"]
    b_mode: IntParam,
}

impl Default for LaneParams {
    fn default() -> Self {
        let int = |name: &str, max| IntParam::new(name, 0, IntRange::Linear { min: 0, max });
        Self {
            a_len: int("A length", 15),
            b_len: int("B length", 15),
            a_mode: int("A mode", 1),
            b_mode: int("B mode", 1),
        }
    }
}

impl NativeClapLayout for TestPlugin<LaneParams> {
    fn panel() -> Panel {
        Panel::default()
    }
}

#[test]
fn step_graphs_bind_device_data_per_selection_and_action_menus_follow_it() {
    type P = TestPlugin<LaneParams>;
    let instance = Instance::new::<P>();
    let graph_labels = |name: &str| GraphLabels {
        name: bilingual(name, name),
        description: bilingual(name, name),
        hide_title: false,
        signal_taps: BTreeMap::new(),
        asset_slot: None,
        waveform_markers: false,
        waveform_toolbar: false,
        waveform_slice_controls: None,
        audition_note: None,
        trim_unit: None,
        title_params: Vec::new(),
    };
    let steps = GraphBinding::new(GraphConfig::Steps)
        .bind("len", "{lane}_len")
        .bind("mode", "{lane}_mode")
        .data("values", "lane.{lane}")
        .actions("template");
    let mut panel = panel(Cell::graph_half(0, 0, 8, 2, steps));
    let page = &mut panel.grid.pages[0];
    page.cols = 10;
    page.cells.extend([
        Cell::half(
            0,
            2,
            8,
            Half::Bottom,
            WidgetKind::Segment,
            CellParam::choice("lane", "Lane", vec![("a", "A"), ("b", "B")]),
        ),
        Cell::graph(
            8,
            0,
            2,
            1,
            GraphBinding::new(GraphConfig::SampleGrid).data("values", "grid"),
        ),
        Cell::half(
            8,
            2,
            2,
            Half::Bottom,
            WidgetKind::ActionMenu,
            CellParam::Actions {
                key: "template",
                label: "Template",
                follows: Some("lane"),
                lists: vec![vec![(1, "Pluck"), (2, "Swell")], vec![(20, "Major")]],
            },
        ),
    ]);
    panel.graph_labels = [
        ((0, 0), graph_labels("Steps")),
        ((0, 2), graph_labels("Wave")),
    ]
    .into();
    panel
        .parameter_labels
        .insert(ParamId::new("template"), bilingual("Template", "Vorlage"));
    let array = |key: &str, min, max| DataArray {
        key: key.into(),
        len: 16,
        min,
        max,
        default: 0,
        style: Some(DataStyle::Stack),
        format: None,
        modes: Vec::new(),
        rows: Vec::new(),
    };
    let mut arpeggio = array("lane.b", -12, 24);
    arpeggio.modes = vec![
        DataMode {
            min: -12,
            max: 24,
            format: None,
        },
        DataMode {
            min: 0,
            max: 24,
            format: Some(DataFormat::Note),
        },
    ];
    panel.device_data = DeviceData {
        arrays: vec![array("lane.a", 0, 15), arpeggio, array("grid", 0, 7)],
        action_labels: [(1, bilingual("Pluck", "Zupfen"))].into(),
    };
    // SAFETY: The instance is the initialized wrapper for P.
    let bytes = unsafe { compile::<P>(instance.0, &panel) }.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value["required_capabilities"],
        json!([CAP_DEVICE_DATA, CAP_CELL_SELECTIONS])
    );
    assert_eq!(value["device_data"][1]["modes"][1]["format"], "note");
    let graph = &value["pages"][0]["cells"][0];
    assert_eq!(graph["follows"], "lane");
    assert_eq!(graph["graph"]["kind"], "steps");
    assert_eq!(graph["graph"]["actions"], "template");
    assert_eq!(
        graph["graph"]["variants"][0]["data"],
        json!({"values": "lane.a"})
    );
    assert_eq!(
        graph["graph"]["variants"][1]["data"],
        json!({"values": "lane.b"})
    );
    assert_eq!(
        value["pages"][0]["cells"][2]["graph"]["data"],
        json!({"values": "grid"})
    );
    let menu = &value["pages"][0]["cells"][3];
    assert_eq!(menu["widget"], "action_menu");
    assert_eq!(menu["follows"], "lane");
    assert_eq!(menu["labels"]["de"], "Vorlage");
    assert_eq!(menu["actions"][0][0]["labels"]["de"], "Zupfen");
    assert_eq!(menu["actions"][0][1]["labels"], json!({"en": "Swell"}));
    let layout = NativeLayout::parse(&bytes).unwrap();
    assert_eq!(layout.data_array("grid").map(|(index, _)| index), Some(2));

    // A graph takes no condition: the layout would drop it.
    let graph = &mut panel.grid.pages[0].cells[2];
    let unconditional = graph.clone();
    *graph = graph.clone().enabled_when(ParamId::new("a_len"), 0.0, 0.0);
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &panel) }.is_err());
    panel.grid.pages[0].cells[2] = unconditional;

    // One list per selector option.
    let Some(CellParam::Actions { lists, .. }) = panel.grid.pages[0]
        .cells
        .last_mut()
        .map(|cell| &mut cell.param)
    else {
        unreachable!()
    };
    lists.pop();
    // SAFETY: As above.
    assert!(unsafe { compile::<P>(instance.0, &panel) }.is_err());
}

fn labels_of(pairs: &[(&str, &str)]) -> Labels {
    pairs
        .iter()
        .map(|(tag, text)| ((*tag).to_owned(), (*text).to_owned()))
        .collect()
}

#[test]
fn compacted_labels_read_as_before_in_every_tag() {
    let panel = Panel {
        default_locale: "de".into(),
        ..Panel::default()
    };
    let labels = labels_of(&[
        ("de", "Filter"),
        ("en", "Tone"),
        ("en-US", "Filter"),
        ("fr", "Filter"),
    ]);
    let compacted = compact(labels.clone(), &panel);
    assert_eq!(
        compacted.keys().map(String::as_str).collect::<Vec<_>>(),
        ["de", "en", "en-US"]
    );
    for tag in ["de", "en", "en-US", "en-GB", "fr"] {
        assert_eq!(
            localized_label(&compacted, tag, "de"),
            localized_label(&labels, tag, "de"),
            "{tag}"
        );
    }
}

#[test]
fn a_full_label_is_left_out_only_when_every_locale_derives_it_whatever_its_case() {
    use komponist_model::params::layout::{TableEntry, TableGroup, ValueTable};
    let panel = Panel {
        default_locale: "en".into(),
        locales: vec!["en".into(), "de".into()],
        ..Panel::default()
    };
    let table = ValueTable {
        key: "targets".into(),
        params: Vec::new(),
        entries: vec![
            TableEntry {
                label: "Op 1 · Level".into(),
                menu_label: Some("Level".into()),
                group: Some(0),
                unit: None,
            },
            TableEntry {
                label: "Op 1 · Pan".into(),
                menu_label: Some("Pan".into()),
                group: Some(0),
                unit: None,
            },
        ],
        groups: vec![TableGroup {
            label: "Op 1".into(),
            parent: None,
            prefix: Some("Op 1 · ".into()),
        }],
        units: Vec::new(),
    };
    // The German full text of the first entry is given under an upper-case tag.
    let labels = TableLabels {
        entries: vec![
            labels_of(&[("en", "Op 1 · Level"), ("DE", "Op 1 · Pegel!")]),
            labels_of(&[("en", "Op 1 · Pan")]),
        ],
        menu_entries: vec![
            Some(labels_of(&[("en", "Level")])),
            Some(labels_of(&[("en", "Pan")])),
        ],
        groups: vec![labels_of(&[("en", "Op 1")])],
        prefixes: vec![Some(labels_of(&[("en", "Op 1 · ")]))],
    };
    let wire = compile_table(&table, Some(&labels), &panel).unwrap();
    assert_eq!(
        wire["entries"][0]["labels"]["DE"], "Op 1 · Pegel!",
        "{wire}"
    );
    assert!(wire["entries"][1].get("labels").is_none(), "{wire}");
}
