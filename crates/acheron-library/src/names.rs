//! Comparison of titles across spellings.

/// A title in comparable form. German umlauts are written `ü`, `ue` or `u`, so there are two
/// spellings and one common spelling is enough to be equal.
#[derive(Debug, Clone)]
pub struct Name {
    spellings: [String; 2],
}

/// How well two names fit, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Similarity {
    Exact,
    /// Only spaces or a leading article differ.
    Loose,
    /// A typo or two in a long name.
    Fuzzy,
}

impl Name {
    pub fn new(name: &str) -> Self {
        Self {
            spellings: [normalize(name, true), normalize(name, false)],
        }
    }

    /// Equal for names that find the same in a search. "Über" and "Ueber" do not.
    pub fn key(&self) -> &str {
        &self.spellings[1]
    }

    pub fn is_empty(&self) -> bool {
        self.spellings[0].is_empty()
    }

    pub fn compare(&self, other: &Self) -> Option<Similarity> {
        let any = |same: fn(&str, &str) -> bool| {
            self.spellings
                .iter()
                .any(|a| other.spellings.iter().any(|b| same(a, b)))
        };
        if self.is_empty() || other.is_empty() {
            None
        } else if any(|a, b| a == b) {
            Some(Similarity::Exact)
        } else if any(|a, b| compact(a) == compact(b)) {
            Some(Similarity::Loose)
        } else if any(is_typo) {
            Some(Similarity::Fuzzy)
        } else {
            None
        }
    }
}

/// Without a leading article and without spaces.
fn compact(name: &str) -> String {
    const ARTICLES: &[&str] = &["the ", "a ", "an ", "der ", "die ", "das "];
    ARTICLES
        .iter()
        .find_map(|article| name.strip_prefix(article))
        .unwrap_or(name)
        .replace(' ', "")
}

fn is_typo(a: &str, b: &str) -> bool {
    const MIN_LENGTH: usize = 10;
    let length = a.chars().count().min(b.chars().count());
    // "Part 2" and "Part 3" are one letter apart but never the same title.
    let numbers = |s: &str| -> Vec<String> {
        s.split(' ')
            .filter(|t| t.contains(|c: char| c.is_numeric()))
            .map(ToOwned::to_owned)
            .collect()
    };
    length >= MIN_LENGTH && numbers(a) == numbers(b) && distance(a, b) <= length / MIN_LENGTH
}

/// Levenshtein distance.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let replace = diagonal + usize::from(x != *y);
            diagonal = row[j + 1];
            row[j + 1] = replace.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

fn normalize(name: &str, umlauts_as_two: bool) -> String {
    const COMBINING_DIAERESIS: char = '\u{308}';
    let mut text = String::with_capacity(name.len());
    let mut chars = name.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = chars.next() {
        // macOS stores umlauts as letter plus combining mark.
        let c = match (c, chars.peek()) {
            ('a', Some(&COMBINING_DIAERESIS)) => 'ä',
            ('o', Some(&COMBINING_DIAERESIS)) => 'ö',
            ('u', Some(&COMBINING_DIAERESIS)) => 'ü',
            _ => c,
        };
        match c {
            '&' => text.push_str(" and "),
            '\'' | '’' | '‘' | '`' | '´' | 'ʼ' | '\u{300}'..='\u{36f}' => {}
            'ä' | 'ö' | 'ü' => {
                text.push_str(base_letters(c));
                if umlauts_as_two {
                    text.push('e');
                }
            }
            _ if !base_letters(c).is_empty() => text.push_str(base_letters(c)),
            _ if c.is_alphanumeric() => text.push(c),
            _ => text.push(' '),
        }
    }
    text.split_whitespace()
        .enumerate()
        .map(|(index, token)| match token {
            "und" => "and",
            // Sequels; a single "i", "v" or "x" is more often a letter.
            _ if index > 0 => roman(token),
            _ => token,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn roman(token: &str) -> &str {
    match token {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        _ => token,
    }
}

/// Accented Latin letters without the accent, empty for everything else.
fn base_letters(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'ğ' => "g",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => "i",
        'ł' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'œ' => "oe",
        'ř' => "r",
        'ś' | 'š' | 'ş' | 'ș' => "s",
        'ß' => "ss",
        'ť' | 'ţ' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_spellings() {
        use Similarity::{Exact, Fuzzy, Loose};
        for (a, b, expected) in [
            ("Über uns", "ueber uns", Some(Exact)),
            ("Über uns", "Uber.Uns", Some(Exact)),
            ("U\u{308}ber uns", "Über uns", Some(Exact)),
            ("Amélie", "AMELIE", Some(Exact)),
            ("Straße", "Strasse", Some(Exact)),
            ("Law & Order", "Law and Order", Some(Exact)),
            ("Hänsel und Gretel", "Haensel & Gretel", Some(Exact)),
            ("Grey's Anatomy", "Greys Anatomy", Some(Exact)),
            ("Mission: Impossible", "Mission Impossible", Some(Exact)),
            ("Rocky II", "Rocky 2", Some(Exact)),
            ("進撃の巨人", "進撃の巨人", Some(Exact)),
            ("Spider-Man", "Spiderman", Some(Loose)),
            ("The Matrix", "Matrix", Some(Loose)),
            ("S.H.I.E.L.D.", "SHIELD", Some(Loose)),
            ("Shawshank Redemption", "Shawshenk Redemption", Some(Fuzzy)),
            ("Matrix Part 2 Extra", "Matrix Part 3 Extra", None),
            ("Rocky II", "Rocky III", None),
            ("Alien", "Aliens", None),
            ("Frozen", "The Frozen Ground", None),
            ("!!!", "???", None),
        ] {
            assert_eq!(Name::new(a).compare(&Name::new(b)), expected, "{a} / {b}");
        }
    }
}
