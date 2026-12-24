//! Addon manifests: which catalogs and title data an addon offers.

use acheron_core::media::{CatalogInfo, MediaKind};
use serde_json::Value;

use crate::http::Failure;
use crate::{json, text};

pub struct Manifest {
    pub name: String,
    pub catalogs: Vec<Catalog>,
    meta: Vec<MetaResource>,
}

pub struct Catalog {
    pub info: CatalogInfo,
    /// Type in upstream URLs; `anime` differs from the kind.
    pub upstream_type: String,
    pub upstream_id: String,
    /// Can be opened without a search term.
    pub browsable: bool,
}

/// Empty lists mean "no restriction".
struct MetaResource {
    types: Vec<String>,
    prefixes: Vec<String>,
}

impl Manifest {
    pub fn parse(value: &Value) -> Result<Self, Failure> {
        let id = json::text(value, &["id"]).ok_or(Failure::Malformed)?;
        let name = json::text(value, &["name"]).unwrap_or_else(|| id.clone());
        let types = json::texts(value, &["types"]);
        let prefixes = json::texts(value, &["idPrefixes"]);
        let meta = json::items(value, "resources")
            .iter()
            .filter_map(|resource| match resource {
                Value::String(name) if name == "meta" => Some(MetaResource {
                    types: types.clone(),
                    prefixes: prefixes.clone(),
                }),
                Value::Object(fields) if resource["name"] == "meta" => {
                    let own = |key: &str, inherited: &[String]| match fields.get(key) {
                        Some(Value::Array(_)) => json::texts(resource, &[key]),
                        _ => inherited.to_vec(),
                    };
                    Some(MetaResource {
                        types: own("types", &types),
                        prefixes: own("idPrefixes", &prefixes),
                    })
                }
                _ => None,
            })
            .collect();
        Ok(Self {
            catalogs: json::items(value, "catalogs")
                .iter()
                .filter_map(|catalog| Catalog::parse(catalog, &id))
                .collect(),
            name: text::plain_dashes(&name),
            meta,
        })
    }

    /// Browsable catalog with this id.
    pub fn catalog(&self, id: &str) -> Option<&Catalog> {
        self.catalogs
            .iter()
            .find(|catalog| catalog.browsable && catalog.info.id == id)
    }

    /// Upstream types to ask for a title, best first. Empty if the addon does not know it.
    pub fn meta_types(&self, kind: MediaKind, id: &str) -> Vec<&'static str> {
        let candidates: &[&'static str] = match kind {
            MediaKind::Movie => &["movie"],
            MediaKind::Series => &["series", "anime"],
        };
        candidates
            .iter()
            .copied()
            .filter(|candidate| {
                self.meta.iter().any(|resource| {
                    let explicit = resource.types.iter().any(|t| t == candidate);
                    (explicit || resource.types.is_empty() && *candidate != "anime")
                        && (resource.prefixes.is_empty()
                            || resource.prefixes.iter().any(|p| id.starts_with(p.as_str())))
                })
            })
            .collect()
    }
}

impl Catalog {
    /// `None` for kinds Acheron does not show and catalogs that need more than a genre or a term.
    fn parse(value: &Value, addon_id: &str) -> Option<Self> {
        let upstream_type = json::text(value, &["type"])?;
        let upstream_id = json::text(value, &["id"])?;
        let kind = MediaKind::parse(&upstream_type)?;

        let extra = json::items(value, "extra");
        let mut supported = json::texts(value, &["extraSupported"]);
        let mut required = json::texts(value, &["extraRequired"]);
        for entry in extra {
            // Old manifests list plain names.
            let Some(name) = entry
                .as_str()
                .map(str::to_owned)
                .or_else(|| json::text(entry, &["name"]))
            else {
                continue;
            };
            if entry["isRequired"] == true {
                required.push(name.clone());
            }
            supported.push(name);
        }
        let supports = |name: &str| supported.iter().chain(&required).any(|s| s == name);
        let requires = |name: &str| required.iter().any(|r| r == name);

        if required.iter().any(|r| r != "genre" && r != "search") {
            return None;
        }
        let genres = extra
            .iter()
            .find(|entry| entry["name"] == "genre")
            .map(|entry| json::texts(entry, &["options"]))
            .filter(|options| !options.is_empty())
            .or_else(|| supports("genre").then(|| json::texts(value, &["genres"])))
            .unwrap_or_default();
        let genre_required = requires("genre");
        let name = readable_name(
            &json::text(value, &["name"]).unwrap_or_default(),
            &upstream_type,
        );
        Some(Self {
            info: CatalogInfo {
                id: text::base64_url(&format!("{addon_id}/{upstream_type}/{upstream_id}")),
                kind,
                name,
                genre_required,
                searchable: supports("search") && !genre_required,
                paged: supports("skip"),
                genres,
            },
            upstream_type,
            upstream_id,
            browsable: !requires("search"),
        })
        // Nobody could pick a genre of an empty list.
        .filter(|catalog| !genre_required || !catalog.info.genres.is_empty())
    }
}

/// Addons call the lists of all types the same ("Popular"), so the type is added.
fn readable_name(name: &str, upstream_type: &str) -> String {
    let (noun, hints): (&str, &[&str]) = match upstream_type {
        "movie" => ("movies", &["movie", "film"]),
        "anime" => ("anime", &["anime"]),
        _ => ("series", &["series", "show", "anime"]),
    };
    let name = text::plain_dashes(name);
    let lower = name.to_lowercase();
    if name.is_empty() {
        let mut noun = noun.to_owned();
        noun[..1].make_ascii_uppercase();
        noun
    } else if hints.iter().any(|hint| lower.contains(hint)) {
        name
    } else {
        format!("{name} {noun}")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn names_say_what_is_in_the_list() {
        for (name, kind, expected) in [
            ("Popular", "movie", "Popular movies"),
            ("Popular", "series", "Popular series"),
            ("Top Airing", "anime", "Top Airing anime"),
            ("Netflix Shows", "series", "Netflix Shows"),
            ("Top – Films", "movie", "Top - Films"),
            ("", "series", "Series"),
        ] {
            assert_eq!(readable_name(name, kind), expected);
        }
    }

    #[test]
    fn meta_support_respects_types_and_prefixes() {
        const NONE: [&str; 0] = [];
        let manifest = Manifest::parse(&json!({
            "id": "a", "types": ["movie", "series"], "idPrefixes": ["tt"],
            "resources": ["catalog", { "name": "meta", "types": ["anime"], "idPrefixes": ["kitsu:"] }]
        }))
        .unwrap();
        assert_eq!(manifest.meta_types(MediaKind::Series, "kitsu:1"), ["anime"]);
        assert_eq!(manifest.meta_types(MediaKind::Series, "tt1"), NONE);
        assert_eq!(manifest.meta_types(MediaKind::Movie, "kitsu:1"), NONE);
    }

    #[test]
    fn catalogs_only_for_searching_are_not_browsable() {
        let manifest = Manifest::parse(&json!({
            "id": "a",
            "catalogs": [
                { "type": "movie", "id": "find", "name": "Find", "extra": [{ "name": "search", "isRequired": true }] },
                { "type": "tv", "id": "live", "name": "Live" },
                { "type": "movie", "id": "empty", "name": "X", "extra": [{ "name": "genre", "isRequired": true }] },
            ]
        }))
        .unwrap();
        assert_eq!(manifest.catalogs.len(), 1);
        assert!(manifest.catalogs[0].info.searchable && !manifest.catalogs[0].browsable);
    }
}
