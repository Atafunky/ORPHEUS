//! The words of a Workshop script in the client's language and in English
//! (`data/workshop_names_174.json`).
//!
//! The client exports a script in its own language. The names come from the client's Workshop
//! catalogue (`0x054`) and from its heroes, maps and game modes. The few words the catalogue does
//! not list, such as `rule`, are found through their English text.

use std::{collections::BTreeSet, path::Path};

use orpheus_stu::{Asset, Object, Value};
use serde::Serialize;

use crate::{Install, Output, Result, asset_error};

pub const WORKSHOP_NAMES: &str = "data/workshop_names_174.json";

const GENERIC_SETTINGS_TYPE: u16 = 0x054;
const STRING_TYPE: u16 = 0x07C;
const HERO_TYPE: u16 = 0x075;
const MAP_HEADER_TYPE: u16 = 0x09F;
const GAMEMODE_TYPE: u16 = 0x0C5;

const STU_WORKSHOP_VALUES: u32 = 0xA21A_7043;
const STU_WORKSHOP_ACTIONS: u32 = 0xB85A_66BB;
const DISPLAY_NAME: u32 = 0x5DB9_1CE2;
const VALUE_PARAMETERS: u32 = 0xCF17_DD30;
const ACTION_PARAMETERS: u32 = 0xBC2A_8DA3;

/// The words that open a block or a list. They are lower case in every script.
const BLOCK_WORDS: &[&str] = &[
    "settings",
    "variables",
    "global",
    "player",
    "subroutines",
    "disabled",
    "rule",
    "event",
    "conditions",
    "actions",
];

/// Events, their filters and the ways to wait.
const EVENT_WORDS: &[&str] = &[
    "Ongoing - Global",
    "Ongoing - Each Player",
    "Player Earned Elimination",
    "Player Dealt Final Blow",
    "Player Dealt Damage",
    "Player Took Damage",
    "Player Died",
    "Player Dealt Healing",
    "Player Received Healing",
    "Player Joined Match",
    "Player Left Match",
    "Player Dealt Knockback",
    "Player Received Knockback",
    "Subroutine",
    "All",
    "Team 1",
    "Team 2",
    "Ignore Condition",
    "Abort When False",
    "Restart When True",
];

/// Colors, which other screens word their own way.
const COLORS: &[&str] = &[
    "White",
    "Yellow",
    "Green",
    "Purple",
    "Red",
    "Blue",
    "Aqua",
    "Orange",
    "Sky Blue",
    "Turquoise",
    "Lime Green",
    "Black",
    "Gray",
    "Violet",
    "Rose",
];

/// How a script uses a word; it tells two meanings of one localized word apart.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
enum Use {
    /// Opens a block or a list: `rule`, `actions`.
    Block,
    /// Takes arguments: `Health(...)`.
    Call,
    /// Stands alone: `Event Player`, `Team 1`.
    Plain,
}

#[derive(Debug, Serialize)]
struct WorkshopName {
    name: String,
    english: String,
    r#use: Use,
}

#[derive(Default)]
struct Names {
    seen: BTreeSet<(String, String, Use)>,
    /// Every English word added, also where the client's language keeps it.
    english: BTreeSet<String>,
    /// The words the client's language takes over from English.
    same: BTreeSet<String>,
    names: Vec<WorkshopName>,
}

impl Names {
    fn add(&mut self, install: &Install, text: u64, used: Use) {
        let (Some(name), Some(english)) = (install.string(text), install.english_string(text))
        else {
            return;
        };
        let (name, english) = (name.trim().to_owned(), english.trim().to_owned());
        if name.is_empty() || english.is_empty() {
            return;
        }
        self.english.insert(english.clone());
        if name == english {
            self.same.insert(name);
            return;
        }
        if !self.seen.insert((name.clone(), english.clone(), used)) {
            return;
        }
        self.names.push(WorkshopName {
            name,
            english,
            r#use: used,
        });
    }
}

pub fn derive(install: &Install, _out: &Path) -> Result<Vec<Output>> {
    let mut names = Names::default();
    let mut catalogues = 0;
    for (_, asset) in install.stu_all(&install.guids(GENERIC_SETTINGS_TYPE)) {
        let Ok(asset) = asset else {
            continue;
        };
        let Some(root) = asset.root() else {
            continue;
        };
        if matches!(root.class, STU_WORKSHOP_VALUES | STU_WORKSHOP_ACTIONS) {
            catalogues += 1;
            // Values and actions before the choices of their arguments.
            for choices in [false, true] {
                catalogue_names(install, &asset, root, choices, &mut names);
            }
        }
    }
    if catalogues != 2 {
        return Err(asset_error(format!(
            "expected the Workshop's two catalogues, found {catalogues}"
        )));
    }
    // Other screens word a choice their own way; the catalogue's wording is the script's.
    let listed = names.english.clone();
    for text in install.guids(STRING_TYPE) {
        let Some(english) = install.english_string(text) else {
            continue;
        };
        if BLOCK_WORDS.contains(&english.as_str()) {
            names.add(install, text, Use::Block);
        } else if EVENT_WORDS.contains(&english.as_str())
            || (COLORS.contains(&english.as_str()) && !listed.contains(&english))
        {
            names.add(install, text, Use::Plain);
        }
    }
    for (kind, field) in [
        (HERO_TYPE, "m_0EDCE350"),
        (MAP_HEADER_TYPE, "m_displayName"),
        (GAMEMODE_TYPE, "m_displayName"),
    ] {
        for (_, asset) in install.stu_all(&install.guids(kind)) {
            if let Some(text) = asset
                .ok()
                .and_then(|asset| asset.root().map(|root| root.guid(field)))
            {
                names.add(install, text, Use::Plain);
            }
        }
    }
    // The German client gives two actions one name, the English name of the first.
    let Names { same, names, .. } = names;
    let names: Vec<_> = names
        .into_iter()
        .filter(|name| !same.contains(&name.name))
        .collect();
    Ok(vec![Output::json_typed(WORKSHOP_NAMES, &names)])
}

fn field(object: &Object, hash: u32) -> Option<&Value> {
    let mut fields = object.fields.iter();
    fields
        .find(|(field, _)| *field == hash)
        .map(|(_, value)| value)
}

/// The named entries of one catalogue: its values and actions, or their arguments' choices.
fn catalogue_names(
    install: &Install,
    asset: &Asset,
    entry: &Object,
    choices: bool,
    names: &mut Names,
) {
    for (_, value) in &entry.fields {
        let Value::Array(items) = value else {
            continue;
        };
        for item in items.iter().filter_map(|item| asset.resolve(item)) {
            let text = match field(item, DISPLAY_NAME) {
                Some(Value::Guid(text)) => *text,
                _ => 0,
            };
            // Only values and actions have a parameter list, possibly an empty one.
            let arguments = field(item, VALUE_PARAMETERS)
                .or_else(|| field(item, ACTION_PARAMETERS))
                .map(|list| matches!(list, Value::Array(list) if !list.is_empty()));
            if text != 0 && arguments.is_none() == choices {
                let used = if arguments == Some(true) {
                    Use::Call
                } else {
                    Use::Plain
                };
                names.add(install, text, used);
            }
            if arguments.is_none() {
                catalogue_names(install, asset, item, choices, names);
            }
        }
    }
}
