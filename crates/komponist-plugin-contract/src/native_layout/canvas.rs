//! Validation of canvas cells: the document's `canvas` object, and a canvas's key, labels, view
//! box, live channels (#585) and FM topology against its page.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{Cell, LayoutError, MAX_CANVAS_LABELS, NativeLayout, Page, Widget, array_of, check};

/// Whether a cell's `canvas` object has the documented shape. A view box, labels and live
/// channels need the device-canvas capability, an FM topology the FM-topology one.
pub(super) fn canvas_object(canvas: &Value, device_canvas: bool, fm_topology: bool) -> bool {
    canvas.is_object()
        && canvas["name"].is_object()
        && canvas["description"].is_object()
        && ["view_box", "labels", "live"]
            .iter()
            .all(|key| canvas.get(key).is_none() || device_canvas)
        && canvas
            .get("view_box")
            .is_none_or(|size| array_of(size, Value::is_u64))
        && canvas.get("labels").is_none_or(|labels| {
            labels.as_object().is_some_and(|labels| {
                labels.len() <= MAX_CANVAS_LABELS && labels.values().all(Value::is_object)
            })
        })
        && canvas.get("live").is_none_or(|live| {
            live.is_object()
                && live["tap"].is_string()
                && live
                    .get("channels")
                    .is_some_and(|channels| array_of(channels, Value::is_string))
        })
        && canvas.get("fm_topology").is_none_or(|fm| {
            fm_topology
                && fm.is_object()
                && fm.get("carriers").is_none_or(|carriers| {
                    carriers.as_array().is_some_and(|carriers| {
                        carriers.len() <= crate::device_canvas::MAX_FM_OPERATORS
                            && carriers.iter().all(Value::is_object)
                    })
                })
        })
}

impl NativeLayout {
    /// A canvas cell of `page`. Its key is unique in the document (`canvas_keys`); an FM topology
    /// names one of the page's `selectors` and binds each carrier to its own mini fader of the
    /// page (`carrier_cells`).
    pub(super) fn validate_canvas<'c>(
        &self,
        page: &Page,
        cell: &'c Cell,
        selectors: &BTreeMap<&str, usize>,
        canvas_keys: &mut BTreeSet<&'c String>,
        carrier_cells: &mut BTreeSet<(u8, u8)>,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        check(
            cell.param_id.is_none() && cell.labels.is_none() && cell.graph.is_none(),
            "canvas binding",
        )?;
        let canvas = cell
            .canvas
            .as_ref()
            .ok_or(LayoutError::Invalid("missing canvas"))?;
        check(
            crate::device_canvas::canvas_key(&canvas.key)
                && canvas_keys.insert(&canvas.key)
                && canvas_keys.len() <= crate::device_canvas::MAX_CANVASES,
            "canvas key",
        )?;
        self.validate_labels(&canvas.name, locales, true)?;
        self.validate_labels(&canvas.description, locales, true)?;
        check(
            canvas
                .view_box
                .is_none_or(|[w, h]| w > 0 && h > 0 && !canvas.horizontal_viewport)
                && canvas
                    .labels
                    .keys()
                    .all(|key| crate::device_canvas::canvas_key(key))
                && canvas.live.as_ref().is_none_or(|live| {
                    let mut names = BTreeSet::new();
                    crate::signal_taps::valid_key(&live.tap)
                        && (1..=crate::signal_taps::MAX_LIVE_CHANNELS)
                            .contains(&live.channels.len())
                        && live.channels.iter().all(|name| {
                            crate::device_canvas::canvas_key(name) && names.insert(name)
                        })
                })
                && (canvas.fm_topology.is_none()
                    || canvas.view_box.is_none()
                        && canvas.labels.is_empty()
                        && canvas.live.is_none()),
            "canvas view box, labels or live channels",
        )?;
        for labels in canvas.labels.values() {
            self.validate_labels(labels, locales, true)?;
        }
        if let Some(fm) = &canvas.fm_topology {
            let count = selectors.get(fm.selector.as_str()).copied().unwrap_or(0);
            check(
                (2..=crate::device_canvas::MAX_FM_OPERATORS).contains(&count)
                    && !canvas.show_title
                    && !canvas.horizontal_viewport
                    && fm.carriers.iter().all(|carrier| {
                        usize::from(carrier.operator) < count
                            && carrier_cells.insert((carrier.col, carrier.row))
                            && page.cells.iter().any(|cell| {
                                cell.widget == Widget::MiniFader
                                    && cell.col == carrier.col
                                    && cell.row == carrier.row
                            })
                    }),
                "FM topology selector or carrier binding",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::super::tests::parameter;
    use super::super::{
        CAP_CELL_SELECTIONS, CAP_DEVICE_CANVAS, CAP_OPTION_VARIANTS, CAP_SLIDER_LISTS, LayoutError,
        NativeLayout,
    };
    use crate::params::param_flags;

    /// An instrument page (#585): a part selector named by the model, a drawn canvas with
    /// labels and live channels, and the selected part's sliders.
    /// The documented instrument page: a canvas, a part selector whose options follow the
    /// model and a slider list that follows the part.
    fn instrument_layout() -> Value {
        serde_json::from_slice(include_bytes!(
            "../../../../docs/device-extensions/canvas-example.json"
        ))
        .unwrap()
    }

    #[test]
    fn instrument_pages_bind_canvases_parts_and_sliders() {
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let value = instrument_layout();
        let layout = parse(&value).unwrap();
        let cells = &layout.pages[0].cells;
        let selector = cells[0].selector.as_ref().unwrap();
        assert_eq!(selector.options_at(Some(1.0), 0.0)[1]["en"], "Strings");
        assert_eq!(selector.options_at(Some(0.0), 0.0)[1]["en"], "Bar");
        assert_eq!(selector.options_at(Some(5.0), 0.0)[1]["en"], "Bar");
        assert_eq!(selector.options_at(None, 0.0)[1]["en"], "Bar");

        // The slider list may carry the part selector itself, as tabs.
        let mut tabs = value.clone();
        let own = tabs["pages"][0]["cells"][0]["selector"].take();
        let cells_json = tabs["pages"][0]["cells"].as_array_mut().unwrap();
        cells_json.remove(0);
        cells_json[1]["selector"] = own;
        cells_json[1].as_object_mut().unwrap().remove("follows");
        let layout_tabs = parse(&tabs).unwrap();
        let list_cell = &layout_tabs.pages[0].cells[1];
        assert_eq!(list_cell.selector.as_ref().unwrap().key, "part");
        let mut undeclared = tabs.clone();
        undeclared["pages"][0]["cells"][1]["slider_list"]["sections"][0][0]["part"] =
            serde_json::json!("unknown");
        assert!(parse(&undeclared).is_err());
        let mut both = tabs.clone();
        both["pages"][0]["cells"][1]["follows"] = serde_json::json!("part");
        assert!(parse(&both).is_err());
        let mut linked = tabs;
        linked["pages"][0]["cells"][1]["selector"]["option_headings"] =
            serde_json::json!([{"before": 1, "labels": {"en": "More", "de": "Mehr"}}]);
        assert!(parse(&linked).is_err());

        let list = cells[2].slider_list.as_ref().unwrap();
        assert_eq!(list.min_rows, 3);
        assert_eq!(
            cells[2].parameter_ids().collect::<Vec<_>>(),
            vec![2, 3, 1, 4]
        );
        assert_eq!(cells[0].parameter_ids().collect::<Vec<_>>(), vec![1]);
        let canvas = cells[3].canvas.as_ref().unwrap();
        assert_eq!(canvas.view_box, Some([476, 200]));
        assert_eq!(canvas.labels["pickup"]["en"], "Pickup position");
        assert_eq!(
            canvas.live.as_ref().unwrap().channels,
            ["strikes", "damper"]
        );
        let params = [
            parameter(1, 1.0, 1, param_flags::STEPPED | param_flags::ENUM),
            parameter(2, 1.0, 0, 0),
            parameter(3, 1.0, 0, 0),
            parameter(4, 1.0, 0, 0),
        ];
        assert_eq!(layout.validate_params(&params), Ok(()));
        let mut stepped = params.clone();
        stepped[3] = parameter(4, 2.0, 2, param_flags::STEPPED);
        assert_eq!(layout.validate_params(&stepped), Ok(()));
        let mut model = params.clone();
        model[0] = parameter(1, 2.0, 2, param_flags::STEPPED | param_flags::ENUM);
        assert!(layout.validate_params(&model).is_err());
        assert_eq!(
            layout.validate_params(&params[..3]).unwrap_err(),
            LayoutError::Invalid("unknown parameter ID")
        );

        let cell = "/pages/0/cells";
        for (path, invalid, message) in [
            (
                "/required_capabilities",
                serde_json::json!([CAP_CELL_SELECTIONS, CAP_OPTION_VARIANTS, CAP_SLIDER_LISTS]),
                "canvas object",
            ),
            (
                "/required_capabilities",
                serde_json::json!([CAP_CELL_SELECTIONS, CAP_DEVICE_CANVAS, CAP_SLIDER_LISTS]),
                "cell selections",
            ),
            (
                "/required_capabilities",
                serde_json::json!([CAP_CELL_SELECTIONS, CAP_DEVICE_CANVAS, CAP_OPTION_VARIANTS]),
                "slider list",
            ),
            (
                &format!("{cell}/3/canvas/view_box"),
                serde_json::json!([0, 200]),
                "canvas view box, labels or live channels",
            ),
            (
                &format!("{cell}/3/canvas/live/channels"),
                serde_json::json!(["strikes", "strikes"]),
                "canvas view box, labels or live channels",
            ),
            (
                &format!("{cell}/3/canvas/live/channels"),
                serde_json::json!([]),
                "canvas view box, labels or live channels",
            ),
            (
                &format!("{cell}/3/canvas/labels"),
                serde_json::json!({"Hammer": {"en": "Hammer"}}),
                "canvas view box, labels or live channels",
            ),
            (
                &format!("{cell}/0/selector/option_variants/variants/1"),
                serde_json::json!([{"en": "Hammer"}]),
                "option variants",
            ),
            (
                &format!("{cell}/2/slider_list/sections/1"),
                serde_json::json!([]),
                "slider list binding",
            ),
            (
                &format!("{cell}/2/slider_list/min_rows"),
                0.into(),
                "slider list binding",
            ),
            (
                &format!("{cell}/2/slider_list/sections/0/0/rows/1/shown_when/param_id"),
                3.into(),
                "slider list binding",
            ),
            (
                &format!("{cell}/2/follows"),
                Value::Null,
                "slider list binding",
            ),
            (
                &format!("{cell}/2/widget"),
                "param_list".into(),
                "slider list",
            ),
        ] {
            let mut modified = value.clone();
            *modified.pointer_mut(path).unwrap() = invalid;
            if path.ends_with("follows") {
                modified["pages"][0]["cells"][2]
                    .as_object_mut()
                    .unwrap()
                    .remove("follows");
            }
            assert_eq!(
                parse(&modified).unwrap_err(),
                LayoutError::Invalid(message),
                "{path}"
            );
        }
        let mut sections = value.clone();
        sections["pages"][0]["cells"][2]["slider_list"]["sections"]
            .as_array_mut()
            .unwrap()
            .pop();
        sections["pages"][0]["cells"][2]
            .as_object_mut()
            .unwrap()
            .remove("follows");
        assert!(parse(&sections).is_ok());
    }
}
