//! Language codes of media files: `ger`, `deu`, `de` and `de-DE` all mean German.

/// ISO 639-1, ISO 639-2/T, ISO 639-2/B, English name.
type Language = (&'static str, &'static str, &'static str, &'static str);

const LANGUAGES: &[Language] = &[
    ("ar", "ara", "ara", "Arabic"),
    ("bg", "bul", "bul", "Bulgarian"),
    ("bn", "ben", "ben", "Bengali"),
    ("bs", "bos", "bos", "Bosnian"),
    ("ca", "cat", "cat", "Catalan"),
    ("cs", "ces", "cze", "Czech"),
    ("cy", "cym", "wel", "Welsh"),
    ("da", "dan", "dan", "Danish"),
    ("de", "deu", "ger", "German"),
    ("el", "ell", "gre", "Greek"),
    ("en", "eng", "eng", "English"),
    ("es", "spa", "spa", "Spanish"),
    ("et", "est", "est", "Estonian"),
    ("eu", "eus", "baq", "Basque"),
    ("fa", "fas", "per", "Persian"),
    ("fi", "fin", "fin", "Finnish"),
    ("fr", "fra", "fre", "French"),
    ("ga", "gle", "gle", "Irish"),
    ("gl", "glg", "glg", "Galician"),
    ("he", "heb", "heb", "Hebrew"),
    ("hi", "hin", "hin", "Hindi"),
    ("hr", "hrv", "hrv", "Croatian"),
    ("hu", "hun", "hun", "Hungarian"),
    ("id", "ind", "ind", "Indonesian"),
    ("is", "isl", "ice", "Icelandic"),
    ("it", "ita", "ita", "Italian"),
    ("ja", "jpn", "jpn", "Japanese"),
    ("ka", "kat", "geo", "Georgian"),
    ("kn", "kan", "kan", "Kannada"),
    ("ko", "kor", "kor", "Korean"),
    ("la", "lat", "lat", "Latin"),
    ("lt", "lit", "lit", "Lithuanian"),
    ("lv", "lav", "lav", "Latvian"),
    ("mk", "mkd", "mac", "Macedonian"),
    ("ml", "mal", "mal", "Malayalam"),
    ("mr", "mar", "mar", "Marathi"),
    ("ms", "msa", "may", "Malay"),
    ("nl", "nld", "dut", "Dutch"),
    ("no", "nor", "nor", "Norwegian"),
    ("nb", "nob", "nob", "Norwegian"),
    ("nn", "nno", "nno", "Norwegian Nynorsk"),
    ("pl", "pol", "pol", "Polish"),
    ("pt", "por", "por", "Portuguese"),
    ("ro", "ron", "rum", "Romanian"),
    ("ru", "rus", "rus", "Russian"),
    ("sk", "slk", "slo", "Slovak"),
    ("sl", "slv", "slv", "Slovenian"),
    ("sq", "sqi", "alb", "Albanian"),
    ("sr", "srp", "srp", "Serbian"),
    ("sv", "swe", "swe", "Swedish"),
    ("ta", "tam", "tam", "Tamil"),
    ("te", "tel", "tel", "Telugu"),
    ("th", "tha", "tha", "Thai"),
    ("tl", "tgl", "tgl", "Tagalog"),
    ("tr", "tur", "tur", "Turkish"),
    ("uk", "ukr", "ukr", "Ukrainian"),
    ("ur", "urd", "urd", "Urdu"),
    ("vi", "vie", "vie", "Vietnamese"),
    ("zh", "zho", "chi", "Chinese"),
];

fn find(code: &str) -> Option<&'static Language> {
    let code = code.trim().to_ascii_lowercase();
    let primary = code.split(['-', '_']).next().unwrap_or_default();
    LANGUAGES
        .iter()
        .find(|l| [l.0, l.1, l.2].contains(&primary) || l.3.eq_ignore_ascii_case(&code))
}

/// Two-letter code if the language is known, otherwise the code as given. `None` for the
/// placeholders of files without a language.
pub fn normalize(code: &str) -> Option<String> {
    let trimmed = code.trim().to_ascii_lowercase();
    if matches!(
        trimmed.as_str(),
        "" | "und" | "unk" | "unknown" | "mis" | "mul" | "zxx"
    ) {
        return None;
    }
    Some(find(&trimmed).map_or(trimmed, |l| l.0.to_owned()))
}

pub fn name(code: &str) -> String {
    find(code).map_or_else(|| code.to_ascii_uppercase(), |l| l.3.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_spellings_of_a_language_are_equal() {
        for code in ["de", "ger", "deu", "de-DE", "GER", "German"] {
            assert_eq!(normalize(code).as_deref(), Some("de"), "{code}");
            assert_eq!(name(code), "German");
        }
    }

    #[test]
    fn placeholders_and_rare_languages() {
        assert_eq!(normalize("und"), None);
        assert_eq!(normalize(" "), None);
        assert_eq!(normalize("tlh").as_deref(), Some("tlh"));
        assert_eq!(name("tlh"), "TLH");
    }
}
