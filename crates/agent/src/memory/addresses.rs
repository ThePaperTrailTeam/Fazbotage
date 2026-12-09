//! The address file, `config/addresses.toml`.
//!
//! The file has one table for each game build. The key of the table is the
//! SHA-256 of the game exe. Each field is a pointer chain that the streamer
//! finds with Cheat Engine.

use std::collections::HashMap;

use serde::Deserialize;

/// The names of the fields that the agent knows.
pub const FIELD_NAMES: &[&str] = &[
    "frame",
    "in_battle",
    "turn",
    "hard_mode",
    "party_id",
    "party_hp",
    "party_max_hp",
    "enemy_hp",
    "enemy_max_hp",
    "enemy_count",
    "chip",
    "encounter_counter",
    "battles_won",
    "wipes",
];

/// The error for an address file that the agent cannot use.
#[derive(Debug, thiserror::Error)]
pub enum AddressError {
    #[error("the address file is not valid TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("build {build}: {why}")]
    Invalid { build: String, why: String },
}

/// The type of one value in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    I32,
    U8,
    F64,
}

impl FieldType {
    pub fn size(self) -> usize {
        match self {
            FieldType::I32 => 4,
            FieldType::U8 => 1,
            FieldType::F64 => 8,
        }
    }
}

/// One field: where it is, its type, and the values that make sense.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDef {
    /// The first entry is an offset from the module base. Each later entry
    /// is an offset from the pointer that the previous step reads.
    pub chain: Vec<u32>,
    pub ty: FieldType,
    /// The lowest and the highest value that make sense.
    pub range: (f64, f64),
    /// The number of items. 1 for a single value.
    pub count: u32,
    /// The step between two items, in bytes.
    pub stride: u32,
}

/// The table for one game build.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildTable {
    pub label: String,
    pub module: String,
    pub fields: HashMap<String, FieldDef>,
    pub frame_battle: Vec<i32>,
    pub frame_overworld: Vec<i32>,
    pub party_id_range: (i32, i32),
    pub chip_none: i32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Num {
    I(i64),
    F(f64),
}

impl Num {
    fn f(&self) -> f64 {
        match *self {
            Num::I(i) => i as f64,
            Num::F(f) => f,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawField {
    chain: Vec<u32>,
    #[serde(rename = "type")]
    ty: FieldType,
    range: [Num; 2],
    #[serde(default = "one")]
    count: u32,
    #[serde(default)]
    stride: u32,
}

fn one() -> u32 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBuild {
    label: String,
    module: String,
    #[serde(default)]
    frame_battle: Vec<i32>,
    #[serde(default)]
    frame_overworld: Vec<i32>,
    #[serde(default)]
    party_id_range: Option<[i32; 2]>,
    #[serde(default)]
    chip_none: Option<i32>,
    #[serde(default)]
    fields: HashMap<String, RawField>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(default)]
    builds: HashMap<String, RawBuild>,
}

/// Parses and checks the address file. The keys of the result are the
/// exe hashes in lowercase.
pub fn load_addresses(text: &str) -> Result<HashMap<String, BuildTable>, AddressError> {
    let raw: RawFile = toml::from_str(text)?;
    let mut out = HashMap::new();
    for (hash, b) in raw.builds {
        let bad = |why: String| AddressError::Invalid {
            build: hash.clone(),
            why,
        };
        let mut fields = HashMap::new();
        for (name, f) in b.fields {
            if !FIELD_NAMES.contains(&name.as_str()) {
                return Err(bad(format!("unknown field {name:?}")));
            }
            if f.chain.is_empty() {
                return Err(bad(format!("field {name} has an empty chain")));
            }
            if f.count == 0 || (f.count > 1 && f.stride == 0) {
                return Err(bad(format!(
                    "field {name} needs a count of 1 or more, and a stride for an array"
                )));
            }
            let range = (f.range[0].f(), f.range[1].f());
            if range.0 > range.1 {
                return Err(bad(format!(
                    "field {name} has a range with the low value first"
                )));
            }
            fields.insert(
                name,
                FieldDef {
                    chain: f.chain,
                    ty: f.ty,
                    range,
                    count: f.count,
                    stride: f.stride,
                },
            );
        }
        let table = BuildTable {
            label: b.label,
            module: b.module,
            fields,
            frame_battle: b.frame_battle,
            frame_overworld: b.frame_overworld,
            party_id_range: b.party_id_range.map(|r| (r[0], r[1])).unwrap_or((0, 0)),
            chip_none: b.chip_none.unwrap_or(0),
        };
        out.insert(hash.to_ascii_lowercase(), table);
    }
    Ok(out)
}
