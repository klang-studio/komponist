//! Validation of slider lists (#585): the document's `slider_list` object, its sections and rows
//! against the selector it follows, and its rows against the plugin's parameters.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{
    Cell, LayoutError, MAX_SLIDER_ROWS, MAX_SLIDER_SECTIONS, NativeLayout, array_of, check,
};
use crate::params::{ParamInfo, param_flags};

/// Whether a cell's `slider_list` object has the documented shape; it needs the slider-lists
/// capability (`supported`).
pub(super) fn slider_list_object(list: &Value, supported: bool) -> bool {
    supported
        && list.is_object()
        && list.get("min_rows").is_none_or(Value::is_u64)
        && list.get("sections").is_some_and(|options| {
            array_of(options, |sections| {
                array_of(sections, |section| {
                    section.is_object()
                        && section.get("labels").is_none_or(Value::is_object)
                        && section.get("rows").is_some_and(|rows| {
                            array_of(rows, |row| row.is_object() && row["param_id"].is_u64())
                        })
                })
            })
        })
}

impl NativeLayout {
    /// A slider list: one list of sections per option of the selector it follows (`options`),
    /// nothing else binding it.
    pub(super) fn validate_slider_list(
        &self,
        cell: &Cell,
        options: Option<usize>,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        let list = cell
            .slider_list
            .as_ref()
            .ok_or(LayoutError::Invalid("missing slider list"))?;
        check(
            cell.param_id.is_none()
                && cell.labels.is_none()
                && cell.graph.is_none()
                && cell.canvas.is_none()
                && cell.choices.is_none()
                && cell.selector.as_ref().is_none_or(|selector| {
                    selector.option_headings.is_empty() && selector.linked.is_none()
                })
                && cell.variant_bindings().next().is_none()
                && cell.value_variants.is_empty()
                && Some(list.sections.len()) == options
                && (1..=MAX_SLIDER_ROWS).contains(&usize::from(list.min_rows))
                && list.sections.iter().all(|sections| {
                    (1..=MAX_SLIDER_SECTIONS).contains(&sections.len())
                        && sections
                            .iter()
                            .all(|section| (1..=MAX_SLIDER_ROWS).contains(&section.rows.len()))
                })
                && list
                    .sections
                    .iter()
                    .flatten()
                    .flat_map(|section| &section.rows)
                    .all(|row| {
                        row.shown_when.is_none_or(|when| {
                            when.param_id != row.param_id
                                && when.min.is_finite()
                                && when.max.is_finite()
                                && when.min <= when.max
                        })
                    }),
            "slider list binding",
        )?;
        for section in list.sections.iter().flatten() {
            if let Some(labels) = &section.labels {
                self.validate_labels(labels, locales, true)?;
            }
            for labels in section.rows.iter().filter_map(|row| row.labels.as_ref()) {
                self.validate_labels(labels, locales, true)?;
            }
        }
        Ok(())
    }
}

/// A slider list's rows against the plugin's parameters (`ids`, which holds every ID the cell
/// names): continuous parameters, and conditions inside their parameter's range.
pub(super) fn validate_slider_rows(
    cell: &Cell,
    ids: &BTreeMap<u32, &ParamInfo>,
) -> Result<(), LayoutError> {
    for row in cell
        .slider_list
        .iter()
        .flat_map(|list| list.sections.iter().flatten())
        .flat_map(|section| &section.rows)
    {
        check(
            ids[&row.param_id].flags & param_flags::STEPPED == 0,
            "slider list rows are continuous parameters",
        )?;
        if let Some(condition) = row.shown_when {
            let p = ids[&condition.param_id];
            check(
                condition.max >= p.min && condition.min <= p.max,
                "conditional control range outside its parameter",
            )?;
        }
    }
    Ok(())
}
