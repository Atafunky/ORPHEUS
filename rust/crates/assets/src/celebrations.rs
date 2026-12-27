//! Pure-Rust derivation of `data/celebrations_174.json` from CASC `0x043`
//! (`STUCelebration`) assets so the lobby never relies on hardcoded preset tables.

use std::{collections::BTreeMap, path::Path};

use orpheus_stu::Value;
use serde::Serialize;

use crate::{Install, Output, Result, asset_error, guid_hex, guid_type};

pub const CELEBRATIONS: &str = "data/celebrations_174.json";

const CELEBRATION_TYPE: u16 = 0x043;
const RESOURCE_KEY_TYPE: u16 = 0x0F1;
const VIRTUAL_TYPE: u16 = 0x0D8;
const UNLOCK_TYPE: u16 = 0x025;

#[derive(Serialize)]
struct CelebrationEntry {
    guid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rewards: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    box_type: Option<i64>,
}

pub fn derive(install: &Install, _out: &Path) -> Result<Vec<Output>> {
    let guids = install.guids(CELEBRATION_TYPE);
    let mut entries: BTreeMap<String, CelebrationEntry> = BTreeMap::new();

    for (guid, res) in install.stu_all(&guids) {
        let Ok(asset) = res else {
            continue;
        };
        let Some(root) = asset.root() else {
            continue;
        };
        let mut key: Option<String> = None;
        let mut kind: Option<String> = None;
        let mut rewards: Vec<String> = Vec::new();
        let mut box_type: Option<i64> = None;

        for (hash, val) in &root.fields {
            match val {
                Value::Guid(g) if *g != 0 => match guid_type(*g) {
                    RESOURCE_KEY_TYPE if key.is_none() => key = Some(guid_hex(*g)),
                    VIRTUAL_TYPE if kind.is_none() => kind = Some(guid_hex(*g)),
                    UNLOCK_TYPE => {
                        let hex = guid_hex(*g);
                        if !rewards.contains(&hex) {
                            rewards.push(hex);
                        }
                    }
                    _ => {}
                },
                Value::Array(items) => {
                    for item in items {
                        if let Value::Guid(g) = *item {
                            if g != 0 && guid_type(g) == UNLOCK_TYPE {
                                let hex = guid_hex(g);
                                if !rewards.contains(&hex) {
                                    rewards.push(hex);
                                }
                            }
                        }
                    }
                }
                Value::Int(v) if *hash == 0x2A36_77C3 && *v >= 0 => {
                    box_type = Some(*v);
                }
                _ => {}
            }
        }

        let hex = guid_hex(guid);
        entries.insert(
            hex.clone(),
            CelebrationEntry {
                guid: hex,
                key,
                kind,
                rewards,
                box_type,
            },
        );
    }

    if entries.is_empty() {
        return Err(asset_error("no 0x043 celebration assets derived"));
    }

    let doc = serde_json::json!({
        "format_version": 1,
        "celebrations": entries,
    });
    Ok(vec![Output::json(CELEBRATIONS, &doc)])
}
