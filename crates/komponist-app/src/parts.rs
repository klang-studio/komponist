//! User parts (#579): the saved presets of a device's parameter groups (native layout
//! `param_groups`), one JSON file each in the `parts` folder next to the settings file:
//!
//! ```json
//! {"plugin_id": "org.example.kit", "group": "snare", "name": "Rehearsal Room",
//!  "values": {"snare_tune": 0.4, "snare_wires": 0.7}}
//! ```
//!
//! `values` holds CLAP plain values keyed by the parameter's author ID (the layout's
//! `author_ids`), or by its decimal CLAP ID without that map. Loading ignores values whose
//! parameter is not in the group and gives the group's parameters a file does not list their
//! defaults, as factory parts do. The project never refers to a part file: the part menu finds a
//! part by comparing values.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use komponist_plugin_contract::native_layout::{NativeLayout, ParamGroup};
use serde::{Deserialize, Serialize};

/// The folder next to the settings file.
pub const FOLDER: &str = "parts";
/// The extension of a part file.
pub const EXTENSION: &str = "kppart";
/// A part file larger than this is not read (a group of 1024 parameters with long IDs fits).
const MAX_FILE: u64 = 256 * 1024;
/// How deep below [`FOLDER`] files are found: `<plugin>/<group>/<name>.kppart`.
const MAX_DEPTH: usize = 3;

/// One saved part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartFile {
    /// The CLAP ID of the plugin.
    pub plugin_id: String,
    /// The key of the group.
    pub group: String,
    /// The name in the part menu.
    pub name: String,
    /// CLAP plain values by parameter key ([`param_key`]).
    pub values: BTreeMap<String, f64>,
}

impl PartFile {
    fn valid(&self) -> bool {
        !self.plugin_id.is_empty()
            && !self.group.is_empty()
            && !self.name.trim().is_empty()
            && self.values.values().all(|value| value.is_finite())
    }
}

/// The parts folder for the settings file `settings`.
pub fn folder(settings: &Path) -> PathBuf {
    settings
        .parent()
        .map_or_else(|| PathBuf::from(FOLDER), |dir| dir.join(FOLDER))
}

/// The user's parts of every plugin, as read from the parts folder and saved since.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    parts: Vec<(PathBuf, PartFile)>,
}

impl Library {
    /// The parts in `dir` and its subfolders. Unreadable and malformed files are skipped with a
    /// log line; a missing folder is an empty library.
    pub fn load(dir: &Path) -> Library {
        let mut library = Library::default();
        let mut pending = vec![(dir.to_path_buf(), 0)];
        while let Some((dir, depth)) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() && depth < MAX_DEPTH {
                    pending.push((path, depth + 1));
                } else if kind.is_file() && is_part_file(&path) {
                    match read(&path) {
                        Ok(part) => library.insert(path, part),
                        Err(error) => {
                            log::warn!("part file skipped: {}: {error}", path.display());
                        }
                    }
                }
            }
        }
        library
    }

    /// The parts of group `group` of plugin `plugin_id`, by name.
    pub fn parts<'a>(&'a self, plugin_id: &'a str, group: &'a str) -> Vec<&'a PartFile> {
        let mut parts: Vec<_> = self
            .parts
            .iter()
            .map(|(_, part)| part)
            .filter(|part| part.plugin_id == plugin_id && part.group == group)
            .collect();
        parts.sort_by_cached_key(|part| part.name.to_lowercase());
        parts
    }

    /// Adds `part`, read from or written to `path`; it replaces a part from the same file and a
    /// part of the same plugin, group and name.
    pub fn insert(&mut self, path: PathBuf, part: PartFile) {
        self.parts.retain(|(old_path, old)| {
            *old_path != path
                && !(old.plugin_id == part.plugin_id
                    && old.group == part.group
                    && old.name == part.name)
        });
        self.parts.push((path, part));
    }

    /// The file for `part` in the parts folder `dir`: the file of a part with the same plugin,
    /// group and name, else `<plugin>/<group>/<name>.kppart` with characters a file name cannot
    /// hold replaced, numbered while another part has that file.
    pub fn path_for(&self, dir: &Path, part: &PartFile) -> PathBuf {
        if let Some((path, _)) = self.parts.iter().find(|(_, old)| {
            old.plugin_id == part.plugin_id && old.group == part.group && old.name == part.name
        }) {
            return path.clone();
        }
        let folder = dir
            .join(file_name(&part.plugin_id))
            .join(file_name(&part.group));
        let stem = file_name(&part.name);
        (1..)
            .map(|n| {
                let name = if n == 1 {
                    format!("{stem}.{EXTENSION}")
                } else {
                    format!("{stem} {n}.{EXTENSION}")
                };
                folder.join(name)
            })
            .find(|path| !path.exists() && self.parts.iter().all(|(old, _)| old != path))
            .expect("an unused file name")
    }
}

fn is_part_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

/// `text` as a portable file name: path separators, reserved and control characters become
/// `_`, leading dots and trailing dots and spaces go (Windows), and the name stays short.
fn file_name(text: &str) -> String {
    let name: String = text
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let name = name.trim_start_matches('.').trim_end_matches(['.', ' ']);
    if name.is_empty() {
        "_".to_owned()
    } else {
        name.to_owned()
    }
}

/// Reads one part file.
pub fn read(path: &Path) -> Result<PartFile, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("part file is too large".into());
    }
    let part: PartFile = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if !part.valid() {
        return Err("malformed part file".into());
    }
    Ok(part)
}

/// Writes `part` to `path` atomically, creating its folders.
pub fn write(path: &Path, part: &PartFile) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    let encoded = serde_json::to_string_pretty(part).map_err(|error| error.to_string())?;
    match komponist_session::project_io::write_atomic(path, &encoded, false) {
        Ok(None) => Ok(()),
        Ok(Some(error)) => Err(format!(
            "part was written but could not be flushed: {error}"
        )),
        Err(error) => Err(error.to_string()),
    }
}

/// The key of parameter `id` in a part file: its author ID, else its decimal CLAP ID.
pub fn param_key(layout: &NativeLayout, id: u32) -> String {
    layout
        .author_ids()
        .and_then(|ids| ids.iter().find(|(_, wire)| **wire == id))
        .map_or_else(|| id.to_string(), |(key, _)| key.clone())
}

/// The CLAP ID of the parameter keyed `key` in a part file ([`param_key`]).
pub fn param_id(layout: &NativeLayout, key: &str) -> Option<u32> {
    match layout.author_ids() {
        Some(ids) => ids.get(key).copied(),
        None => key.parse().ok(),
    }
}

/// The values a part of `group` sets: for each parameter of the group, in order, its value from
/// `values` (CLAP ID → plain value) or else `default(id)`. A parameter without either is left out.
pub fn group_values(
    group: &ParamGroup,
    values: &BTreeMap<u32, f64>,
    default: impl Fn(u32) -> Option<f64>,
) -> Vec<(u32, f64)> {
    group
        .params
        .iter()
        .filter_map(|&id| Some((id, values.get(&id).copied().or_else(|| default(id))?)))
        .collect()
}

/// The values a part file of group `group` stores: each parameter of the group that has a
/// `value`, keyed by [`param_key`]; `None` for an unknown group.
pub fn group_file_values(
    layout: &NativeLayout,
    group: &str,
    value: impl Fn(u32) -> Option<f64>,
) -> Option<BTreeMap<String, f64>> {
    let group = layout.param_group(group)?;
    Some(
        group
            .params
            .iter()
            .filter_map(|&id| Some((param_key(layout, id), value(id)?)))
            .collect(),
    )
}

/// The values of user part `part` by CLAP ID; values of unknown parameters are ignored.
pub fn file_values(layout: &NativeLayout, part: &PartFile) -> BTreeMap<u32, f64> {
    part.values
        .iter()
        .filter_map(|(key, &value)| Some((param_id(layout, key)?, value)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str) -> PartFile {
        PartFile {
            plugin_id: "org.example.kit".into(),
            group: "snare".into(),
            name: name.into(),
            values: [("tune".to_owned(), 0.25), ("12".to_owned(), 1.0)].into(),
        }
    }

    fn layout(author_ids: bool) -> NativeLayout {
        let mut document = serde_json::json!({
            "default_locale": "en", "locales": ["en"],
            "required_capabilities": ["param-groups"],
            "pages": [{"key": "snare", "labels": {"en": "Snare"}, "columns": 2, "cells": [
                {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 11}]}],
            "param_groups": [{"key": "snare", "name": {"en": "Snare"}, "params": [11, 12, 13],
                              "page": 0}]
        });
        if author_ids {
            document["author_ids"] = serde_json::json!({"tune": 11, "wires": 12, "tone": 13});
        }
        NativeLayout::parse(&serde_json::to_vec(&document).unwrap()).unwrap()
    }

    #[test]
    fn a_part_survives_its_file_and_the_library_finds_it_by_plugin_and_group() {
        let dir = std::env::temp_dir().join(format!("komponist-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut library = Library::default();
        let funk = part("Funk/Soul");
        let path = library.path_for(&dir, &funk);
        assert_eq!(
            path,
            dir.join("org.example.kit")
                .join("snare")
                .join("Funk_Soul.kppart")
        );
        write(&path, &funk).unwrap();
        library.insert(path.clone(), funk.clone());
        // The same name saves over its file; another name whose file name is taken is numbered.
        assert_eq!(library.path_for(&dir, &funk), path);
        let other = library.path_for(&dir, &part("Funk:Soul"));
        assert_eq!(other.file_name().unwrap(), "Funk_Soul 2.kppart");
        std::fs::write(dir.join("broken.kppart"), "{").unwrap();
        std::fs::write(dir.join("notes.txt"), "{}").unwrap();

        let loaded = Library::load(&dir);
        assert_eq!(loaded.parts("org.example.kit", "snare"), [&funk]);
        assert!(loaded.parts("org.example.kit", "kick").is_empty());
        assert!(loaded.parts("org.example.other", "snare").is_empty());
        assert!(
            Library::load(&dir.join("missing"))
                .parts("x", "y")
                .is_empty()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parts_sort_by_name_and_replace_one_of_the_same_name() {
        let mut library = Library::default();
        library.insert("b".into(), part("Zimmer"));
        library.insert("a".into(), part("altbau"));
        let mut louder = part("Zimmer");
        louder.values.insert("tone".into(), 0.5);
        library.insert("c".into(), louder.clone());
        let names: Vec<_> = library
            .parts("org.example.kit", "snare")
            .iter()
            .map(|part| part.name.as_str())
            .collect();
        assert_eq!(names, ["altbau", "Zimmer"]);
        assert_eq!(library.parts("org.example.kit", "snare")[1], &louder);
    }

    #[test]
    fn values_are_keyed_by_author_id_or_clap_id_and_missing_ones_take_the_default() {
        let named = layout(true);
        assert_eq!(param_key(&named, 11), "tune");
        assert_eq!(param_id(&named, "wires"), Some(12));
        // Without the map, the key of a parameter is its decimal CLAP ID.
        let plain = layout(false);
        assert_eq!(param_key(&plain, 11), "11");
        assert_eq!(param_id(&plain, "tune"), None);

        let group = named.param_group("snare").unwrap();
        // „12“ is no author ID of this layout: ignored.
        let values = file_values(&named, &part("Funk"));
        assert_eq!(values, [(11, 0.25)].into());
        let defaults = |id: u32| (id != 13).then_some(0.5);
        assert_eq!(
            group_values(group, &values, defaults),
            [(11, 0.25), (12, 0.5)]
        );
        let values = file_values(&plain, &part("Funk"));
        assert_eq!(values, [(12, 1.0)].into());
    }

    #[test]
    fn malformed_parts_and_odd_names_are_handled() {
        assert!(!part(" ").valid());
        let mut infinite = part("Funk");
        infinite.values.insert("x".into(), f64::INFINITY);
        assert!(!infinite.valid());
        assert_eq!(file_name("..hidden. "), "hidden");
        assert_eq!(file_name("a\u{7}b"), "a_b");
        assert_eq!(file_name("..."), "_");
    }
}
