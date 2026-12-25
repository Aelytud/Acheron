//! What people added to library titles, laid over what catalogs and files say.

use std::collections::HashMap;

use acheron_core::media::{
    ImageSlot, LibraryFile, MediaKind, TitleDetail, TitleEdit, TitleExtra, TitleSummary,
};

/// Address of a stored picture. The time makes it a new address after every change, so that
/// browsers may keep the picture forever.
fn address(kind: MediaKind, extra: &TitleExtra, slot: ImageSlot, original: bool) -> Option<String> {
    let image = extra.images.iter().find(|i| i.slot == slot)?;
    // A picture out of the video only fills a gap.
    if image.automatic && original {
        return None;
    }
    // The part that must stay visible travels with the address, also into lists that keep it.
    let focus = image
        .focus
        .map_or_default(|focus| format!("&focus={}-{}", focus.x, focus.y));
    Some(format!(
        "/api/v1/titles/{}/{}/images/{}?v={}{focus}",
        kind.as_str(),
        encode(&extra.title_id),
        slot.as_str(),
        image.updated_at.timestamp_micros(),
    ))
}

fn encode(id: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(id.len());
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~:".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub fn apply_to_summary(title: &mut TitleSummary, extra: &TitleExtra) {
    let edit = &extra.edit;
    if let Some(poster) = address(title.kind, extra, ImageSlot::Poster, title.poster.is_some()) {
        title.poster = Some(poster);
    }
    let has_background = title.background.is_some();
    if let Some(picture) = address(title.kind, extra, ImageSlot::Background, has_background) {
        title.background = Some(picture);
    }
    if let Some(name) = &edit.name {
        title.name.clone_from(name);
        // The logo is the old name as a picture.
        title.logo = None;
    }
    for (new, old) in [
        (&edit.year, &mut title.year),
        (&edit.description, &mut title.description),
    ] {
        if new.is_some() {
            old.clone_from(new);
        }
    }
    title.rating = edit.rating.or(title.rating);
    if !edit.genres.is_empty() {
        title.genres.clone_from(&edit.genres);
    }
}

pub fn apply_to_detail(detail: &mut TitleDetail, extra: &TitleExtra) {
    apply_to_summary(&mut detail.summary, extra);
    let edit = &extra.edit;
    for (new, old) in [
        (&edit.runtime, &mut detail.runtime),
        (&edit.country, &mut detail.country),
    ] {
        if new.is_some() {
            old.clone_from(new);
        }
    }
    for (new, old) in [
        (&edit.cast, &mut detail.cast),
        (&edit.directors, &mut detail.directors),
    ] {
        if !new.is_empty() {
            old.clone_from(new);
        }
    }
}

/// Everything added, by title.
pub struct Extras(HashMap<String, TitleExtra>);

impl Extras {
    pub fn new(extras: Vec<TitleExtra>) -> Self {
        Self(
            extras
                .into_iter()
                .map(|e| (e.title_id.clone(), e))
                .collect(),
        )
    }

    pub fn apply(&self, titles: &mut [TitleSummary]) {
        for title in titles {
            if let Some(extra) = self.0.get(&title.id) {
                apply_to_summary(title, extra);
            }
        }
    }

    /// Name and poster in the list of files.
    pub fn apply_to_files(&self, files: &mut [LibraryFile]) {
        for file in files {
            if let Some(extra) = self.0.get(&file.effective_title_id()) {
                let mut title = super::library::summary(file);
                apply_to_summary(&mut title, extra);
                if extra.edit.name.is_some() {
                    file.title_name = Some(title.name);
                }
                file.title_poster = title.poster;
            }
        }
    }
}

/// Trimmed, without empty entries; the message names the field that is wrong.
pub fn check(mut edit: TitleEdit) -> Result<TitleEdit, (&'static str, String)> {
    for (name, value, max) in [
        ("name", &mut edit.name, 200),
        ("year", &mut edit.year, 20),
        ("description", &mut edit.description, 5000),
        ("runtime", &mut edit.runtime, 40),
        ("country", &mut edit.country, 200),
    ] {
        *value = value
            .take()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        let is_bad = |c: char| c.is_control() && !(name == "description" && c == '\n');
        if value
            .as_ref()
            .is_some_and(|v| v.chars().count() > max || v.contains(is_bad))
        {
            return Err((name, format!("must be at most {max} printable characters")));
        }
    }
    for (name, values) in [
        ("genres", &mut edit.genres),
        ("cast", &mut edit.cast),
        ("directors", &mut edit.directors),
    ] {
        *values = values
            .iter()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .collect();
        if values.len() > 50
            || values
                .iter()
                .any(|v| v.chars().count() > 100 || v.contains(char::is_control))
        {
            return Err((
                name,
                "must be at most 50 names of 100 characters".to_owned(),
            ));
        }
    }
    if edit.rating.is_some_and(|r| !(0.0..=10.0).contains(&r)) {
        return Err(("rating", "must be between 0 and 10".to_owned()));
    }
    Ok(edit)
}

/// Type of an uploaded picture by its first bytes; what the browser claims does not count.
pub fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => Some("image/png"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use acheron_core::media::ImageInfo;
    use chrono::DateTime;

    use super::*;

    fn extra(automatic: bool) -> TitleExtra {
        TitleExtra {
            title_id: "a/b".into(),
            images: vec![ImageInfo {
                slot: ImageSlot::Poster,
                automatic,
                focus: None,
                revision: 1,
                updated_at: DateTime::from_timestamp(1, 0).unwrap(),
            }],
            ..TitleExtra::default()
        }
    }

    #[test]
    fn a_picture_of_the_video_only_fills_a_gap() {
        let own = "/api/v1/titles/movie/a%2Fb/images/poster?v=1000000";
        let of = |automatic, original| {
            address(
                MediaKind::Movie,
                &extra(automatic),
                ImageSlot::Poster,
                original,
            )
        };
        assert_eq!(of(true, true), None);
        assert_eq!(of(true, false).as_deref(), Some(own));
        assert_eq!(of(false, true).as_deref(), Some(own));
    }

    #[test]
    fn edits_are_tidied_and_checked() {
        let edit = TitleEdit {
            name: Some("  Holiday ".into()),
            year: Some(" ".into()),
            genres: vec![" Family ".into(), String::new()],
            ..TitleEdit::default()
        };
        let edit = check(edit).unwrap();
        assert_eq!(edit.name.as_deref(), Some("Holiday"));
        assert_eq!(edit.year, None);
        assert_eq!(edit.genres, ["Family"]);
        let bad = TitleEdit {
            rating: Some(11.0),
            ..TitleEdit::default()
        };
        assert_eq!(check(bad).unwrap_err().0, "rating");
    }

    #[test]
    fn only_pictures_are_pictures() {
        assert_eq!(picture_type(&[0xFF, 0xD8, 0xFF, 0]), Some("image/jpeg"));
        assert_eq!(picture_type(b"<svg onload=x>"), None);
    }
}
