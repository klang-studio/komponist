//! Undo labels as message ids (WP-73, i18n evaluation §7.7 (internal notes), `docs/I18N.md`).
//!
//! The model keeps a step's label as an opaque `String` and stays free of texts. The app passes
//! a **message id** from `locales/*/undo.ftl` (`"undo-quantize"`) when it applies an edit or
//! begins a gesture, and resolves it only where it shows a label ([`text`], [`App::undo_text`]),
//! so a language switch relabels the steps already made.
//!
//! - A static label is the id itself: `"undo-quantize"`.
//! - A label with a name in it carries the name after a unit separator (U+001F):
//!   [`param`], [`device_param`] and [`plugin_state`] build `"undo-param\u{1f}Cutoff"`.
//! - Anything else is content or not yet migrated and shows as it is: a take's name
//!   ("Take 1"), the labels the views still send (WP-74).

use komponist_i18n::Lang;

use crate::app::App;

/// Separates the id from the name inside a label.
const SEP: char = '\u{1f}';

fn with_arg(id: &str, arg: &str) -> String {
    format!("{id}{SEP}{arg}")
}

/// A card parameter changed: "Cutoff ändern" / "Change Cutoff".
pub fn param(name: &str) -> String {
    with_arg("undo-param", name)
}

/// A parameter without a name: "hexa: Parameter ändern".
pub fn device_param(plugin: &str) -> String {
    with_arg("undo-param-unnamed", plugin)
}

/// A state the plugin reports on its own (its GUI): "Surge XT: Zustand ändern".
pub fn plugin_state(plugin: &str) -> String {
    with_arg("undo-plugin-state", plugin)
}

/// A part loaded from a device's part menu (#579): „Teil laden: Snare, Funk“. Group and part
/// names are the device's texts in the UI language (content), each behind its own separator.
pub fn load_part(part: &str, name: &str) -> String {
    format!("undo-load-part{SEP}{part}{SEP}{name}")
}

/// A track macro changed. The slot index is zero-based in the model.
pub fn track_macro(name: &str, index: u8) -> String {
    if name.is_empty() {
        with_arg("undo-macro-value-slot", &(u16::from(index) + 1).to_string())
    } else {
        with_arg("undo-macro-value", name)
    }
}

/// What one device-data edit did (#424): the step and sample editors' own kind of edit, so the
/// editor and the undo label share one list.
pub use komponist_ui::widgets::device::graph::data::DataOp;

fn data_op_id(op: DataOp) -> &'static str {
    match op {
        DataOp::Draw => "undo-device-data-draw",
        DataOp::Reset => "undo-device-data-reset",
        DataOp::Value => "undo-device-data-value",
        DataOp::Paste => "undo-device-data-paste",
        DataOp::Reverse => "undo-device-data-reverse",
        DataOp::Flip => "undo-device-data-flip",
        DataOp::ShiftLeft => "undo-device-data-shift-left",
        DataOp::ShiftRight => "undo-device-data-shift-right",
        DataOp::Clear => "undo-device-data-clear",
    }
}

/// A device-data edit of the graph named `target`: „Sequenz · Lautst.: Umkehren“.
pub fn device_data(op: DataOp, target: &str) -> String {
    with_arg(data_op_id(op), target)
}

/// An action chosen from an action menu: „Vorlage: Zupfen“. Both names are the device's own
/// texts in the UI language, so the label is content.
pub fn device_action(menu: &str, action: &str) -> String {
    format!("{menu}: {action}")
}

/// The text of a stored `label` in `lang` (module docs).
pub fn text(lang: Lang, label: &str) -> String {
    if let Some((id, arg)) = label.split_once(SEP) {
        match id {
            "undo-param" => return lang.undo_param(arg),
            "undo-param-unnamed" => return lang.undo_param_unnamed(arg),
            "undo-plugin-state" => return lang.undo_plugin_state(arg),
            "undo-macro-value" => return lang.undo_macro_value(arg),
            "undo-macro-value-slot" => return lang.undo_macro_value_slot(arg),
            "undo-device-data-draw" => return lang.undo_device_data_draw(arg),
            "undo-device-data-reset" => return lang.undo_device_data_reset(arg),
            "undo-device-data-value" => return lang.undo_device_data_value(arg),
            "undo-device-data-paste" => return lang.undo_device_data_paste(arg),
            "undo-device-data-reverse" => return lang.undo_device_data_reverse(arg),
            "undo-device-data-flip" => return lang.undo_device_data_flip(arg),
            "undo-device-data-shift-left" => return lang.undo_device_data_shift_left(arg),
            "undo-device-data-shift-right" => return lang.undo_device_data_shift_right(arg),
            "undo-device-data-clear" => return lang.undo_device_data_clear(arg),
            "undo-load-part" => {
                if let Some((part, name)) = arg.split_once(SEP) {
                    return lang.undo_load_part(part, name);
                }
            }
            _ => {}
        }
    }
    lang.by_id(label)
        .map_or_else(|| label.to_owned(), str::to_owned)
}

impl App {
    /// The label of the step Undo would take back, in the UI language.
    pub fn undo_text(&self) -> Option<String> {
        self.doc().undo_label().map(|l| text(self.lang, l))
    }

    /// The label of the step Redo would apply again, in the UI language.
    pub fn redo_text(&self) -> Option<String> {
        self.doc().redo_label().map(|l| text(self.lang, l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_ids_resolve_and_content_stays() {
        assert_eq!(text(Lang::De, "undo-quantize"), "Quantisieren");
        assert_eq!(text(Lang::En, "undo-quantize"), "Quantize");
        assert_eq!(text(Lang::En, "Take 1"), "Take 1");
        assert_eq!(text(Lang::En, "Lautstärke"), "Lautstärke");
        assert_eq!(text(Lang::De, ""), "");
    }

    #[test]
    fn labels_with_names() {
        assert_eq!(text(Lang::De, &param("Cutoff")), "Cutoff ändern");
        assert_eq!(text(Lang::En, &param("Cutoff")), "Change Cutoff");
        assert_eq!(
            text(Lang::De, &track_macro("Open", 0)),
            "Spur-Makro „Open“ ändern"
        );
        assert_eq!(text(Lang::En, &track_macro("", 4)), "Change Track Macro 5");
        assert_eq!(
            text(Lang::De, &load_part("Snare", "Funk")),
            "Teil laden: Snare, Funk"
        );
        assert_eq!(
            text(Lang::En, &load_part("Snare", "Funk")),
            "Load Part: Snare, Funk"
        );
        assert_eq!(
            text(Lang::De, &plugin_state("Surge XT")),
            "Surge XT: Zustand ändern"
        );
        assert_eq!(
            text(Lang::En, &device_param("Hexa")),
            "Hexa: Change Parameter"
        );
        assert_eq!(
            text(Lang::De, &device_data(DataOp::Reverse, "Sequenz · Lautst.")),
            "Sequenz · Lautst.: Umkehren"
        );
        assert_eq!(
            text(
                Lang::En,
                &device_data(DataOp::ShiftLeft, "Sequence · Volume")
            ),
            "Sequence · Volume: Shift Left"
        );
        assert_eq!(
            text(Lang::De, &device_action("Vorlage", "Zupfen")),
            "Vorlage: Zupfen"
        );
    }

    /// Every `"undo-…"` literal in the sources is a message (a typo would show the raw id).
    #[test]
    fn every_id_in_the_sources_exists() {
        fn visit(dir: &std::path::Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for part in text.split('"').skip(1).step_by(2) {
                        if part.starts_with("undo-")
                            && part.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
                        {
                            found.push((path.display().to_string(), part.to_owned()));
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(found.len() > 40, "{}", found.len());
        for (file, id) in found {
            let known = Lang::De.by_id(&id).is_some()
                || [
                    "undo-param",
                    "undo-param-unnamed",
                    "undo-plugin-state",
                    "undo-macro-value",
                    "undo-macro-value-slot",
                    "undo-load-part",
                ]
                .contains(&id.as_str())
                || id.starts_with("undo-device-data-")
                    && text(Lang::De, &with_arg(&id, "x")) != with_arg(&id, "x");
            assert!(known, "{file}: unknown undo id {id}");
        }
    }
}
