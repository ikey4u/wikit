use serde::{Deserialize, Serialize};

use super::{Bookmark, Result};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct WordNote {
    pub id: u32,
    pub title: String,
    pub text: String,
    pub entry: Option<Bookmark>,
}

pub(super) fn save_note(
    notes: &mut Vec<WordNote>,
    id: Option<u32>,
    title: String,
    text: String,
    entry: Option<Bookmark>,
) -> Result<WordNote> {
    let title = title.trim();
    if title.is_empty() || text.trim().is_empty() {
        return Err("Enter a note title and text".into());
    }
    if title.chars().count() > 200 || text.len() > 128 * 1024 {
        return Err("The note is too long".into());
    }
    let matched = if let Some(id) = id {
        Some(
            notes
                .iter()
                .position(|note| note.id == id)
                .ok_or("This note no longer exists")?,
        )
    } else {
        entry.as_ref().and_then(|entry| {
            notes
                .iter()
                .position(|note| note.entry.as_ref() == Some(entry))
        })
    };
    let (id, entry) = match matched {
        Some(index) => {
            let previous = notes.remove(index);
            (previous.id, previous.entry)
        }
        None => {
            let id = notes
                .iter()
                .map(|note| note.id)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or("No note identifiers are available")?;
            (id, entry)
        }
    };
    let note = WordNote {
        id,
        title: title.into(),
        text,
        entry,
    };
    notes.insert(0, note.clone());
    Ok(note)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ReadingPreferences {
    pub font_size: u8,
    pub line_spacing: u8,
    pub preserve_dictionary_style: bool,
    pub bilingual_examples: bool,
}

impl Default for ReadingPreferences {
    fn default() -> Self {
        Self {
            font_size: 17,
            line_spacing: 18,
            preserve_dictionary_style: true,
            bilingual_examples: true,
        }
    }
}

impl ReadingPreferences {
    pub(super) fn validate(&self) -> Result<()> {
        if !matches!(self.font_size, 17 | 19 | 22) || !matches!(self.line_spacing, 15 | 18 | 20) {
            return Err("Invalid reading preferences".into());
        }
        Ok(())
    }

    pub(super) fn stylesheet(&self) -> String {
        // A dictionary's stylesheet follows these defaults so it can preserve its own layout.
        // Translation markup must be explicit. Arbitrary imported HTML cannot be classified.
        let translations = if self.bilingual_examples {
            ""
        } else {
            "[data-example-translation],.example-translation{display:none!important}"
        };
        format!(
            "body{{font-family:system-ui,sans-serif;margin:20px;font-size:{}px;line-height:{:.1};overflow-wrap:anywhere}}img,video{{max-width:100%}}article+article{{border-top:1px solid #ddd;margin-top:24px}}{translations}",
            self.font_size,
            f64::from(self.line_spacing) / 10.0
        )
    }
}
