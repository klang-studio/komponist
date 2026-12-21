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
    let fits_option = |sections: &[super::SliderSection], count| {
        let room = cell_height(rows)
            - if list.canvas_navigation {
                HEADER
            } else {
                slider_metrics::tabs_height(count, list.tab_sets.is_some())
            };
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
    };
    let Some(sets) = &list.tab_sets else {
        return list.sections.iter().all(|s| fits_option(s, tabs));
    };
    let mut covered = BTreeSet::new();
    tabs == list.sections.len()
        && (2..=super::MAX_SELECTION_OPTIONS).contains(&sets.variants.len())
        && sets.variants.iter().all(|set| {
            set.len() >= 2
                && set.windows(2).all(|pair| pair[0] < pair[1])
                && set.iter().all(|&i| {
                    covered.insert(i);
                    list.sections
                        .get(i)
                        .is_some_and(|s| fits_option(s, set.len()))
                })
        })
        && covered.len() == tabs
}
use crate::params::ParamInfo;

/// Whether a cell's `slider_list` object has the documented shape; it needs the slider-lists
/// capability (`supported`).
pub(super) fn slider_list_object(list: &Value, supported: bool, tab_sets_supported: bool) -> bool {
    supported
        && list.is_object()
        && list.get("tab_sets").is_none_or(|sets| {
            tab_sets_supported
                && sets.is_object()
                && sets["param_id"].is_u64()
                && array_of(&sets["variants"], |set| array_of(set, Value::is_u64))
        })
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
            (!list.canvas_navigation || (cell.selector.is_some() && list.tab_sets.is_none()))
                && cell.param_id.is_none()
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
            for row in &section.rows {
                if let Some(bypass) = &row.bypass {
                    self.validate_labels(&bypass.labels, locales, true)?;
                    check(
                        row.param_id != bypass.param_id
                            && self
                                .parameter_value_table(row.param_id)
                                .is_some_and(|table| table.groups.is_empty()),
                        "bypass requires a flat value table",
                    )?;
                }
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
    if let Some(sets) = cell
        .slider_list
        .as_ref()
        .and_then(|list| list.tab_sets.as_ref())
    {
        let p = ids[&sets.param_id];
        check(
            p.flags & crate::params::param_flags::STEPPED != 0
                && p.step_count as usize + 1 == sets.variants.len()
                && p.max - p.min == f64::from(p.step_count),
            "invalid tab selector driver",
        )?;
    }
    for row in cell
        .slider_list
        .iter()
        .flat_map(|list| list.sections.iter().flatten())
        .flat_map(|section| &section.rows)
    {
        if let Some(bypass) = &row.bypass {
            let switch = ids[&bypass.param_id];
            check(
                switch.min == 0.
                    && switch.max == 1.
                    && switch.step_count == 1
                    && switch.flags & crate::params::param_flags::STEPPED != 0,
                "row bypass must be a switch",
            )?;
        }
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
            bypass: None,
            param_id,
            labels: None,
            card_labels: None,
            shown_when: shown_when.map(|(param_id, min, max)| EnabledWhen { param_id, min, max }),
        }
    }

    fn list(rows: Vec<SliderRow>, labels: bool, min_rows: u8) -> SliderList {
        SliderList {
            canvas_navigation: false,
            tab_sets: None,
            sections: vec![vec![SliderSection {
                part: None,
                labels: labels.then(Default::default),
                rows,
            }]],
            min_rows,
        }
    }

    #[test]
    fn tab_sets_must_cover_the_options_in_order_and_fit_each_step() {
        let mut l = list((0..5).map(|id| row(id, None)).collect(), false, 1);
        for id in 5..10 {
            l.sections
                .extend(list(vec![row(id, None)], false, 1).sections);
        }
        let mut valid = |first: Vec<usize>| {
            l.tab_sets = Some(super::super::SliderTabSets {
                param_id: 10,
                variants: vec![first, vec![1, 2, 3, 4, 5]],
            });
            fits(&l, 6, 2)
        };
        assert!(valid(vec![0, 1, 5]));
        assert!(!valid(vec![1, 5]));
        assert!(!valid(vec![0, 1, 1]));
        assert!(!valid(vec![0, 6]));
        assert!(!valid(vec![0, 1, 2, 3]));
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
