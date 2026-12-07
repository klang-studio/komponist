use super::*;

fn info(id: u32) -> ParamInfo {
    ParamInfo {
        id,
        name: format!("Parameter {id}"),
        module: String::new(),
        min: 0.0,
        max: 1.0,
        default: 0.25,
        step_count: 0,
        flags: 0,
    }
}

fn value(id: u32, value: f64) -> ParamValue {
    ParamValue {
        id,
        value,
        text: value.to_string(),
    }
}

fn loaded(format: PluginFormat) -> ParamLedger {
    let mut ledger = ParamLedger::new(format);
    ledger.load(vec![info(1), info(2)], vec![value(1, 0.25), value(2, 0.25)]);
    ledger
}

#[test]
fn live_reports_and_edits_transition_from_preview_to_persistent() {
    enum Action {
        Report(f64),
        Preview(f64, bool),
        Edit(f64, bool, bool),
    }

    for format in [PluginFormat::Clap, PluginFormat::Vst3] {
        let mut ledger = loaded(format);
        let cases = [
            ("live echo", Action::Report(0.5), 0.5, 0.25, false, false),
            (
                "unchanged base",
                Action::Edit(0.25, false, false),
                0.25,
                0.25,
                false,
                false,
            ),
            (
                "preview",
                Action::Preview(0.75, format == PluginFormat::Vst3),
                0.75,
                0.25,
                true,
                false,
            ),
            (
                "replace preview with base",
                Action::Edit(0.25, false, true),
                0.25,
                0.25,
                false,
                true,
            ),
            (
                "same value with a serial",
                Action::Edit(0.25, true, true),
                0.25,
                0.25,
                false,
                true,
            ),
            (
                "new persistent edit supersedes serial",
                Action::Edit(0.5, false, true),
                0.5,
                0.5,
                false,
                true,
            ),
        ];
        for (name, action, live, base, temporary, pending) in cases {
            match action {
                Action::Report(new) => ledger.report_values(vec![value(1, new), value(99, new)]),
                Action::Preview(new, invalidate) => {
                    assert_eq!(
                        ledger.preview_param(1, new),
                        invalidate,
                        "{format:?}: {name}"
                    );
                }
                Action::Edit(new, serial, invalidate) => {
                    let serial = serial.then(|| NonZeroU32::new(1).unwrap());
                    assert_eq!(
                        ledger.record_edit(1, new, serial),
                        RecordedEdit::Persistent { invalidate },
                        "{format:?}: {name}"
                    );
                    assert_eq!(
                        ledger.pending_param_serials.get(&1),
                        serial.as_ref(),
                        "{name}"
                    );
                }
            }
            assert_eq!(ledger.value(1).unwrap().value, live, "{name}");
            assert_eq!(ledger.base_value(1), Some(base), "{name}");
            assert_eq!(ledger.temporary_params.contains(&1), temporary, "{name}");
            assert_eq!(ledger.has_pending_base_edits(), pending, "{name}");
            assert!(ledger.value(99).is_none(), "{name}");
        }
    }
}

#[test]
fn preset_reports_only_retire_the_matching_write() {
    let stale = NonZeroU32::new(1).unwrap();
    let latest = NonZeroU32::new(2).unwrap();
    let cases = [
        (
            "stale supersession",
            Some(stale),
            None,
            None,
            true,
            0.5,
            0.5,
        ),
        ("stale settlement", None, Some(stale), None, true, 0.5, 0.5),
        (
            "exact supersession",
            Some(latest),
            None,
            None,
            false,
            0.75,
            0.75,
        ),
        (
            "exact settlement",
            None,
            Some(latest),
            None,
            false,
            0.75,
            0.75,
        ),
        (
            "held by automation",
            None,
            Some(latest),
            Some(Some(0.5)),
            true,
            0.5,
            0.5,
        ),
        (
            "inactive automation lane",
            None,
            Some(latest),
            Some(None),
            false,
            0.75,
            0.75,
        ),
        (
            "superseded during automation",
            Some(latest),
            None,
            Some(Some(0.5)),
            false,
            0.75,
            0.5,
        ),
    ];
    for (name, superseded, settled, automation, pending, live, base) in cases {
        let mut ledger = loaded(PluginFormat::Clap);
        ledger.record_edit(1, 0.5, Some(latest));
        if let Some(automation) = automation {
            ledger.set_automated_params(BTreeMap::from([(1, automation)]));
        }

        ledger.accept_preset_values(ReportedPresetValues {
            values: vec![value(1, 0.75), value(99, 0.75)],
            superseded: superseded.into_iter().map(|serial| (1, serial)).collect(),
            settled: settled.into_iter().map(|serial| (1, serial)).collect(),
        });

        assert_eq!(ledger.has_pending_base_edits(), pending, "{name}");
        assert_eq!(ledger.value(1).unwrap().value, live, "{name}");
        assert_eq!(ledger.base_value(1), Some(base), "{name}");
        assert!(ledger.value(99).is_none(), "{name}");
    }
}

#[test]
fn snapshots_apply_format_specific_verification_and_corrections() {
    for format in [PluginFormat::Clap, PluginFormat::Vst3] {
        let clap = format == PluginFormat::Clap;
        let mut ledger = loaded(format);
        ledger.preview_param(1, 0.75);
        ledger.record_edit(2, 0.5, NonZeroU32::new(1));
        let expected = if clap {
            vec![(2, 0.5, true)]
        } else {
            vec![(1, 0.25, false), (2, 0.5, true)]
        };
        assert_eq!(ledger.snapshot_expected(), Some(expected), "{format:?}");
        assert_eq!(ledger.allows_snapshot_for_save(), clap, "{format:?}");
        assert!(
            ledger
                .accept_snapshot(vec![1], vec![(2, 0.625)], false)
                .is_none()
        );
        if clap {
            assert!(
                ledger
                    .accept_snapshot(vec![1], vec![(1, 0.75)], true)
                    .is_none()
            );
        }
        assert_eq!(ledger.base_value(2), Some(0.5));
        assert!(ledger.has_pending_base_edits());

        let update = ledger
            .accept_snapshot(vec![1], vec![(2, 0.625)], true)
            .unwrap();
        let corrections = if clap {
            BTreeMap::from([(1, 0.25)])
        } else {
            BTreeMap::new()
        };
        assert_eq!(update.state.parameter_bases, corrections, "{format:?}");
        assert!(update.bases_changed, "{format:?}");
        assert!(!update.macro_snapshot, "{format:?}");
        assert_eq!(ledger.base_value(2), Some(0.625));
        assert_eq!(ledger.value(2).unwrap().value, 0.625);
        assert!(ledger.pending_param_serials.is_empty());
        assert!(!ledger.has_pending_base_edits());
        assert_eq!(ledger.snapshot_needs_verification(), clap, "{format:?}");
        assert!(ledger.allows_snapshot_for_save());
    }
}

#[test]
fn clap_automation_and_macros_determine_snapshot_bases() {
    let cases = [
        ("macro only", None, false, 0.75, true),
        ("active automation", Some(Some(0.5)), false, 0.5, true),
        (
            "automation without current value",
            Some(None),
            false,
            0.25,
            true,
        ),
        (
            "independent plugin state change",
            Some(Some(0.5)),
            true,
            0.5,
            false,
        ),
    ];
    for (name, automation, dirty, base, macro_snapshot) in cases {
        let mut ledger = loaded(PluginFormat::Clap);
        ledger.record_edit(1, 0.25, NonZeroU32::new(1));
        assert_eq!(
            ledger.set_macro_params(BTreeMap::from([(1, 0.75)]), true),
            Some(vec![])
        );
        assert!(!ledger.has_pending_base_edits(), "{name}");
        if let Some(automation) = automation {
            ledger.set_automated_params(BTreeMap::from([(1, automation)]));
        }
        assert_eq!(
            ledger.record_edit(1, 0.9, None),
            RecordedEdit::Preview { invalidate: false }
        );
        assert_eq!(ledger.base_value(1), Some(0.25));
        assert_eq!(ledger.value(1).unwrap().value, 0.9);
        if dirty {
            ledger.mark_plugin_state_dirty();
        }

        let update = ledger.accept_snapshot(vec![], vec![], true).unwrap();
        assert_eq!(
            update.state.parameter_bases,
            BTreeMap::from([(1, base)]),
            "{name}"
        );
        assert_eq!(update.macro_snapshot, macro_snapshot, "{name}");
        assert!(!ledger.plugin_state_dirty(), "{name}");
    }
}

#[test]
fn removing_drives_and_rescanning_retain_only_applicable_edits() {
    let mut ledger = loaded(PluginFormat::Clap);
    assert!(ledger.set_automated_params(BTreeMap::from([(1, Some(0.5)), (99, Some(0.75))])));
    assert!(ledger.set_automated_params(BTreeMap::new()));
    assert_eq!(ledger.temporary_params, BTreeSet::from([1]));

    for (running, released, base) in [(false, vec![], 0.25), (true, vec![2], 0.75)] {
        assert_eq!(
            ledger.set_macro_params(BTreeMap::from([(2, 0.75)]), running),
            Some(vec![])
        );
        assert_eq!(
            ledger.set_macro_params(BTreeMap::new(), running),
            Some(released)
        );
        assert_eq!(ledger.base_value(2), Some(base));
    }

    ledger.record_edit(1, 0.5, NonZeroU32::new(1));
    let later_edits = BTreeSet::from([1]);
    ledger.retain_pending_edits(&later_edits);
    ledger.restore_values(vec![value(1, 0.25), value(2, 0.625)], &later_edits);
    for (id, base, pending) in [(1, 0.5, true), (2, 0.625, false)] {
        assert_eq!(ledger.base_value(id), Some(base), "parameter {id}");
        assert_eq!(ledger.value(id).unwrap().value, base, "parameter {id}");
        assert_eq!(
            ledger.pending_params.contains(&id),
            pending,
            "parameter {id}"
        );
        assert!(
            !ledger.released_macro_params.contains(&id),
            "parameter {id}"
        );
    }

    ledger.set_automated_params(BTreeMap::from([(1, Some(0.75)), (2, Some(0.75))]));
    ledger.set_macro_params(BTreeMap::from([(2, 0.75)]), true);
    ledger.replace_params(vec![info(2)]);
    assert_eq!(ledger.record_edit(1, 0.75, None), RecordedEdit::Ignored);
    assert!(ledger.value(1).is_none());
    assert!(ledger.base_value(1).is_none());
    assert!(!ledger.has_pending_base_edits());
    assert_eq!(ledger.automated_params, BTreeMap::from([(2, Some(0.75))]));
    assert_eq!(ledger.macro_params, BTreeMap::from([(2, 0.75)]));
}

#[test]
fn clap_snapshot_uses_reconciled_bases_for_pending_edits() {
    let cases = [
        ("captured bytes only", None, 0.625, 0.625, None),
        ("temporary preview", Some(0.75), 0.625, 0.625, Some(0.625)),
        ("within tolerance", Some(0.75), 0.500_000_1, 0.5, Some(0.5)),
    ];
    for (name, preview, verified, base, correction) in cases {
        let mut ledger = loaded(PluginFormat::Clap);
        ledger.record_edit(1, 0.5, NonZeroU32::new(1));
        if let Some(preview) = preview {
            ledger.preview_param(1, preview);
        }

        let update = ledger
            .accept_snapshot(vec![42], vec![(1, verified)], true)
            .unwrap();

        assert_eq!(&*update.state.bytes, &[42], "{name}");
        assert_eq!(
            update.state.parameter_bases.get(&1).copied(),
            correction,
            "{name}"
        );
        assert_eq!(ledger.base_value(1), Some(base), "{name}");
        assert_eq!(update.bases_changed, base != 0.5, "{name}");
        assert!(!ledger.has_pending_base_edits(), "{name}");
    }
}

#[test]
fn rejected_clap_snapshot_leaves_verified_edits_pending() {
    let mut ledger = ParamLedger::new(PluginFormat::Clap);
    ledger.load(vec![info(1), info(2)], vec![value(1, 0.25)]);
    let serial = NonZeroU32::new(1).unwrap();
    ledger.record_edit(1, 0.5, Some(serial));
    // The preview has no persistent base until the plug-in first reports one.
    ledger.preview_param(2, 0.75);
    ledger.mark_plugin_state_dirty();

    assert!(
        ledger
            .accept_snapshot(vec![42], vec![(1, 0.625)], true)
            .is_none()
    );
    assert_eq!(ledger.base_value(1), Some(0.5));
    assert_eq!(ledger.value(1).unwrap().value, 0.5);
    assert_eq!(ledger.pending_param_serials.get(&1), Some(&serial));
    assert!(ledger.has_pending_base_edits());
    assert!(ledger.plugin_state_dirty());

    ledger.report_values(vec![value(2, 0.25)]);
    assert!(
        ledger
            .accept_snapshot(vec![42], vec![(1, 0.625)], true)
            .is_some()
    );
    assert_eq!(ledger.base_value(1), Some(0.625));
    assert!(!ledger.has_pending_base_edits());
}
