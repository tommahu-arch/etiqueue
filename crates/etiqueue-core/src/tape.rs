use serde::{Deserialize, Serialize};

use crate::Error;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tape {
    pub name: String,
    pub width_mm: f32,
    /// Height of the printed area in pixels.
    pub printable_px: u32,
    pub tape_color: String,
    pub text_color: String,
    pub kind: String,
    pub roll_length_m: f32,
}

/// The editable list of tapes, stored as TOML.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TapeList {
    #[serde(rename = "tape")]
    pub tapes: Vec<Tape>,
}

impl TapeList {
    pub fn parse(toml: &str) -> Result<Self, Error> {
        let list: Self = toml::from_str(toml).map_err(|e| Error::TapeList(e.to_string()))?;
        for (i, tape) in list.tapes.iter().enumerate() {
            if !(1..=128).contains(&tape.printable_px) {
                return Err(Error::TapeList(format!(
                    "{}: printable_px must be 1 to 128",
                    tape.name
                )));
            }
            if list.tapes[..i].iter().any(|t| t.name == tape.name) {
                return Err(Error::TapeList(format!("{}: listed twice", tape.name)));
            }
        }
        Ok(list)
    }

    /// The list shipped with the program. Its first entry is the default tape.
    pub fn built_in() -> Result<Self, Error> {
        Self::parse(include_str!("../data/tapes.toml"))
    }

    pub fn get(&self, name: &str) -> Option<&Tape> {
        self.tapes.iter().find(|t| t.name == name)
    }
}
