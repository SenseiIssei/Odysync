//! What leaves the server as text.
//!
//! Package names, notes, file names and error messages were written by
//! somebody else. They are data, so what could hide something in them or
//! rearrange how they are shown is taken out, and each has a limit.

use serde_json::Value;

/// Characters of one text. Longer than any id a source accepts (256).
const LONGEST: usize = 400;

/// Take out what cannot be seen and cut what is too long.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(LONGEST));
    let mut length = 0;
    for c in text.chars() {
        let c = match c {
            '\n' | '\r' | '\t' => ' ',
            c if is_hidden(c) => continue,
            c => c,
        };
        if length == LONGEST {
            out.push('…');
            break;
        }
        out.push(c);
        length += 1;
    }
    out
}

/// [`plain`] for every text in `value`. The keys are ours.
pub fn scrub(value: &mut Value) {
    match value {
        Value::String(text) => *text = plain(text),
        Value::Array(items) => items.iter_mut().for_each(scrub),
        Value::Object(fields) => fields.values_mut().for_each(scrub),
        _ => {}
    }
}

/// Control characters, and those that show nothing or turn the text around.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{180E}' | '\u{FEFF}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E0FFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_taken_out_and_long_texts_cut() {
        assert_eq!(
            plain("Git\u{1b}[31m\u{202e}\u{200b}\u{e0041}\0 2"),
            "Git[31m 2"
        );
        assert_eq!(plain("one\r\ntwo\tthree"), "one  two three");
        assert_eq!(plain("Größe 日本語"), "Größe 日本語");
        assert_eq!(plain(&"é".repeat(LONGEST)).chars().count(), LONGEST);
        let cut = plain(&"é".repeat(LONGEST + 5));
        assert_eq!(cut.chars().count(), LONGEST + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn every_text_in_an_answer_is_scrubbed() {
        let mut value = serde_json::json!({ "a": ["x\u{7}"], "b": { "c": "y\u{202e}" }, "n": 1 });
        scrub(&mut value);
        assert_eq!(
            value,
            serde_json::json!({ "a": ["x"], "b": { "c": "y" }, "n": 1 })
        );
    }
}
