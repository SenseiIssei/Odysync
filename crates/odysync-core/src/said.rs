//! Something said to the user, in a form that can be translated.
//!
//! The front-ends look the sentence up by its id and put the values in; the
//! English sentence is what they show when they have no translation. Ids are
//! stable: rename one and every language loses that sentence.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// For example `cleanup.kept.restart`.
    pub id: String,
    /// Raw values: a number of bytes, a name, a path. Never a finished phrase.
    /// The one that decides between singular and plural is called `n`.
    pub args: BTreeMap<String, Value>,
    /// The English sentence with the values already in it.
    pub en: String,
}

impl Said {
    /// `en` names its values in braces; [`with`](Self::with) fills them in.
    pub fn new(id: &str, en: &str) -> Self {
        Self {
            id: id.into(),
            args: BTreeMap::new(),
            en: en.into(),
        }
    }

    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        let value = value.into();
        let shown = match &value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        self.en = self.en.replace(&format!("{{{name}}}"), &shown);
        self.args.insert(name.into(), value);
        self
    }
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.en)
    }
}

/// The English sentences, for the fields that carry plain text.
pub fn in_english(said: &[Said], separator: &str) -> String {
    let sentences: Vec<&str> = said.iter().map(|s| s.en.as_str()).collect();
    sentences.join(separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_travel_raw_and_the_english_sentence_is_complete() {
        let said = Said::new("disk.hot", "Runs hot at {celsius} °C in {name}.")
            .with("celsius", 74)
            .with("name", "Disk 0");
        assert_eq!(said.to_string(), "Runs hot at 74 °C in Disk 0.");
        assert_eq!(
            serde_json::to_value(&said).unwrap(),
            serde_json::json!({
                "id": "disk.hot",
                "args": { "celsius": 74, "name": "Disk 0" },
                "en": "Runs hot at 74 °C in Disk 0."
            })
        );
    }
}
