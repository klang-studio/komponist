//! Validation of slider lists (#585): the document's `slider_list` object, its sections and rows
//! against the selector it follows, and its rows against the plugin's parameters.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{
    Cell, LayoutError, MAX_SLIDER_ROWS, MAX_SLIDER_SECTIONS, NativeLayout, array_of, check,
    slider_metrics,
};

/// The height of a cell `rows` grid rows high, in points.
fn cell_height(rows: u8) -> f32 {
    use komponist_tokens::device::grid::{CELL, GAP};
    let rows = f32::from(rows.max(1));
    rows * CELL[1] + (rows - 1.0) * GAP
}

/// The most rows of a section that can show at once: every row without a condition, and for
/// each parameter that rows depend on, the most of its rows whose ranges share a value (rows that
/// depend on different parameters may all show).
fn most_shown(rows: &[super::SliderRow]) -> usize {
    let mut drivers: BTreeMap<u32, Vec<(f64, f64)>> = BTreeMap::new();
    let mut always = 0;
    for row in rows {
        match row.shown_when {
            Some(when) => drivers
                .entry(when.param_id)
                .or_default()
                .push((when.min, when.max)),
            None => always += 1,
        }
    }
    always
        + drivers
            .values()
            .map(|ranges| {
                // The most ranges sharing one of their endpoints is the most that overlap.
                ranges
                    .iter()
                    .flat_map(|&(min, max)| [min, max])
                    .map(|value| {
                        ranges
                            .iter()
                            .filter(|(min, max)| (*min..=*max).contains(&value))
                            .count()
                    })
                    .max()
                    .unwrap_or(0)
            })
            .sum::<usize>()
}

/// Whether every option of the list fits a cell `rows` high: the host divides the height left
/// under the tabs evenly among an option's sections, and a section needs its header and at
/// least `min_rows` rows, more if it lists more.
fn fits(list: &super::SliderList, tabs: usize, rows: u8) -> bool {
    use slider_metrics::{HEADER, ROW};
    let room = cell_height(rows) - slider_metrics::tabs_height(tabs);
    list.sections.iter().all(|sections| {
        let tallest = sections
            .iter()
            .map(|section| {
                let header = if section.labels.is_some() {
                    HEADER
                } else {
                    0.0
                };
                let count = most_shown(&section.rows).max(usize::from(list.min_rows));
                header + count as f32 * ROW
            })
            .fold(0.0, f32::max);
        tallest * sections.len() as f32 <= room
    })
}
use crate::params::ParamInfo;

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
                        && section.get("part").is_none_or(Value::is_string)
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
        let tabs = cell
            .selector
            .as_ref()
            .map_or(0, |selector| selector.options.len());
        check(
            fits(list, tabs, cell.rows),
            "slider list does not fit its cell",
        )?;
        for section in list.sections.iter().flatten() {
            if let Some(key) = &section.part {
                check(
                    self.param_group(key).is_some(),
                    "unknown slider section part",
                )?;
            }
            if let Some(labels) = &section.labels {
                self.validate_labels(labels, locales, true)?;
            }
            for labels in section
                .rows
                .iter()
                .flat_map(|row| [&row.labels, &row.card_labels])
                .flatten()
            {
                self.validate_labels(labels, locales, true)?;
            }
        }
        Ok(())
    }
}

/// A slider list's rows against the plugin's parameters (`ids`, which holds every ID the cell
/// names): continuous or stepped parameters, with conditions inside their parameter's range.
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

#[cfg(test)]
mod tests {
    use super::super::{EnabledWhen, SliderList, SliderRow, SliderSection};
    use super::*;

    fn row(param_id: u32, shown_when: Option<(u32, f64, f64)>) -> SliderRow {
        SliderRow {
            param_id,
            labels: None,
            card_labels: None,
            shown_when: shown_when.map(|(param_id, min, max)| EnabledWhen { param_id, min, max }),
        }
    }

    fn list(rows: Vec<SliderRow>, labels: bool, min_rows: u8) -> SliderList {
        SliderList {
            sections: vec![vec![SliderSection {
                part: None,
                labels: labels.then(Default::default),
                rows,
            }]],
            min_rows,
        }
    }

    #[test]
    fn rows_for_different_models_count_once() {
        // Forte's hammer section: two rows always, one per electric model, one for the Upright.
        let rows = vec![
            row(1, None),
            row(2, Some((0, 0.0, 1.0))),
            row(3, Some((0, 2.0, 2.0))),
            row(4, None),
            row(5, None),
        ];
        assert_eq!(most_shown(&rows), 4);
        // Overlapping ranges show together; another driver adds its rows.
        let overlapping = vec![row(1, Some((0, 0.0, 1.0))), row(2, Some((0, 1.0, 2.0)))];
        assert_eq!(most_shown(&overlapping), 2);
        let two_drivers = vec![row(1, Some((0, 0.0, 0.0))), row(2, Some((9, 0.0, 0.0)))];
        assert_eq!(most_shown(&two_drivers), 2);
    }

    #[test]
    fn a_list_must_fit_its_cell() {
        // Forte's mechanism list: 4 tabs over four visible rows in two grid rows.
        let forte = list(
            vec![
                row(1, None),
                row(2, Some((0, 0.0, 1.0))),
                row(3, Some((0, 2.0, 2.0))),
                row(4, None),
                row(5, None),
            ],
            false,
            3,
        );
        assert!(fits(&forte, 4, 2));
        // One grid row holds three rows, not four or a header with three.
        let three = list((1..=3).map(|id| row(id, None)).collect(), false, 1);
        assert!(fits(&three, 0, 1));
        assert!(!fits(
            &list((1..=4).map(|id| row(id, None)).collect(), false, 1),
            0,
            1
        ));
        assert!(!fits(
            &list((1..=3).map(|id| row(id, None)).collect(), true, 1),
            0,
            1
        ));
        // Sixteen tabs leave no room in three grid rows for twelve rows.
        let full = list((1..=12).map(|id| row(id, None)).collect(), false, 1);
        assert!(!fits(&full, 16, 3));
        // min_rows counts even when fewer rows are listed.
        assert!(!fits(&list(vec![row(1, None)], false, 4), 0, 1));
    }
}
