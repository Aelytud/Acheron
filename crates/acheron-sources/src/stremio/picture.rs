//! Addresses of pictures for the browser, without anybody's credentials.
//!
//! Poster services want an API key in every URL, often as part of the path, and pictures that
//! go through AIOStreams can carry the login of the config. Such an address is replaced by the
//! same picture of Metahub, the public source of Cinemeta, or by the fallback it names.

use percent_encoding::percent_decode_str;
use url::Url;

use crate::http::is_http;

/// Services with the key in the path. Compared with the whole URL, because picture proxies embed
/// the original address.
const KEYED_HOSTS: &[&str] = &[
    "ratingposterdb.com",
    "top-posters.com",
    "aioratings.com",
    "openposterdb.com",
];
/// Paths of AIOStreams that continue with a user and a password.
const LOGIN_PATHS: &[&str] = &["stremio", "chilllink", "jellyfin", "seanime"];
/// `/api/v1/proxy/<login>.<data>/<name>` of AIOStreams.
const PROXY_PATH: &str = "/api/v1/proxy/";
/// Self-hosted poster services build `/<key>/imdb/poster-default/tt1.jpg`.
const ID_TYPES: &[&str] = &["imdb", "tmdb", "tvdb"];
const SECRET_NAMES: &[&str] = &["key", "token", "password", "secret", "auth"];
/// Addresses inside addresses; deeper nesting is not trusted.
const MAX_NESTING: u8 = 3;

#[derive(Clone, Copy)]
pub enum Picture {
    Poster,
    Background,
    Logo,
    Thumbnail { season: u32, episode: u32 },
}

impl Picture {
    /// `raw` if it is free of credentials, else a replacement. `imdb_id` is the id of the title,
    /// used if it is an `IMDb` id.
    pub fn address(self, raw: &str, imdb_id: Option<&str>) -> Option<String> {
        let mut url = Url::parse(raw).ok().filter(is_http)?;
        url.set_fragment(None);
        if is_clean(&url, MAX_NESTING) {
            return Some(url.into());
        }
        imdb_id.and_then(|id| self.metahub(id)).or_else(|| {
            let (_, fallback) = url.query_pairs().find(|(name, _)| name == "fallback")?;
            let mut fallback = Url::parse(&fallback).ok().filter(is_http)?;
            fallback.set_fragment(None);
            is_clean(&fallback, MAX_NESTING).then(|| fallback.into())
        })
    }

    fn metahub(self, id: &str) -> Option<String> {
        let digits = id.strip_prefix("tt")?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(match self {
            Self::Poster => format!("https://images.metahub.space/poster/small/{id}/img"),
            Self::Background => format!("https://images.metahub.space/background/medium/{id}/img"),
            Self::Logo => format!("https://images.metahub.space/logo/medium/{id}/img"),
            Self::Thumbnail { season, episode } => {
                format!("https://episodes.metahub.space/{id}/{season}/{episode}/w780.jpg")
            }
        })
    }
}

fn is_clean(url: &Url, nesting: u8) -> bool {
    let text = percent_decode_str(url.as_str())
        .decode_utf8_lossy()
        .to_lowercase();
    if !url.username().is_empty()
        || url.password().is_some()
        || text.contains(PROXY_PATH)
        || KEYED_HOSTS.iter().any(|host| text.contains(host))
        || has_login_path(url)
    {
        return false;
    }
    url.query_pairs().all(|(name, value)| {
        let name = name.to_lowercase();
        if SECRET_NAMES.iter().any(|secret| name.ends_with(secret)) {
            return false;
        }
        // Picture proxies also take addresses without `https:`.
        let inner = Url::parse(&value).ok().filter(Url::has_host).or_else(|| {
            let bare = value.contains('/').then(|| value.trim_start_matches('/'))?;
            Url::parse(&format!("https://{bare}")).ok()
        });
        inner.is_none_or(|inner| nesting > 0 && is_clean(&inner, nesting - 1))
    })
}

fn has_login_path(url: &Url) -> bool {
    let path = percent_decode_str(url.path())
        .decode_utf8_lossy()
        .to_lowercase();
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    segments.iter().enumerate().any(|(position, segment)| {
        let login = LOGIN_PATHS.contains(segment) && segments.len() > position + 2;
        let key = ID_TYPES.contains(segment) && position > 0;
        login || key
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const METAHUB: &str = "https://images.metahub.space/poster/small/tt1/img";

    #[test]
    fn addresses_with_credentials_are_replaced() {
        for raw in [
            "https://api.ratingposterdb.com/KEY/imdb/poster-default/tt1.jpg?fallback=true",
            "https://API.ratingposterdb.com./KEY/tt1.jpg",
            "https://api.top-posters.com/KEY/imdb/poster/tt1.jpg?fallback=true",
            "https://apiv2.aioratings.com/api/KEY/imdb/default/tt1.jpg",
            "https://openposterdb.com/KEY/imdb/poster-default/tt1",
            "https://posters.example.org/KEY/imdb/poster-default/tt1?badge_size=l",
            "https://wsrv.nl/?url=https%3A%2F%2Fapi.ratingposterdb.com%2FKEY%2Ftt1.jpg",
            "https://wsrv.nl/?url=api.ratingposterdb.com%2FKEY%2Ftt1.jpg",
            "https://wsrv.nl/?url=https%3A%2F%2Fimg%2Fa.jpg%3Ftoken%3DKEY",
            "https://aio/stremio/3f0c/KEY/poster/tt1.jpg",
            "https://aio/%73tremio/3f0c/KEY/poster/tt1.jpg",
            "https://aio/api%2Fv1%2Fproxy%2Fu.KEY.data/a.jpg",
            "https://wsrv.nl/?url=img%2Fa.jpg%3FapiKey%3DKEY",
            "https://wsrv.nl/?url=%2F%2Fimg%2Fa.jpg%3Ftoken%3DKEY",
            "https://aio/api/v1/proxy/u.KEY.data/a.jpg",
            "https://aio/api/v1/posters/rpdb?id=tt1&type=movie&apiKey=KEY",
            "https://img/a.jpg?api_key=KEY",
            "https://img/a.jpg?access_token=KEY",
            "https://img/a.jpg?key=KEY",
            "https://user:KEY@img/a.jpg",
        ] {
            let replaced = Picture::Poster.address(raw, Some("tt1"));
            assert_eq!(replaced.as_deref(), Some(METAHUB), "{raw}");
            assert_eq!(Picture::Poster.address(raw, Some("kitsu:1")), None, "{raw}");
        }
    }

    #[test]
    fn a_clean_fallback_is_used_for_other_ids() {
        let redirect = |fallback: &str| {
            let mut url = Url::parse("https://aio/api/v1/posters/rpdb?apiKey=KEY").unwrap();
            url.query_pairs_mut().append_pair("fallback", fallback);
            Picture::Poster.address(url.as_str(), Some("kitsu:1"))
        };
        assert_eq!(
            redirect("https://media.kitsu.io/1.jpg").as_deref(),
            Some("https://media.kitsu.io/1.jpg")
        );
        assert_eq!(redirect("https://api.ratingposterdb.com/KEY/1.jpg"), None);
        assert_eq!(redirect("javascript:alert(1)"), None);
    }

    #[test]
    fn clean_addresses_stay() {
        for raw in [
            METAHUB,
            "https://image.tmdb.org/t/p/w500/abc.jpg",
            "https://img/b.jpg?w=1",
            "https://wsrv.nl/?url=img.example.org/b.jpg&output=image/webp",
        ] {
            assert_eq!(Picture::Logo.address(raw, None).as_deref(), Some(raw));
        }
        assert_eq!(
            Picture::Logo.address("file:///etc/passwd", Some("tt1")),
            None
        );
    }

    #[test]
    fn every_kind_has_its_replacement() {
        let keyed = "https://img/a.jpg?token=KEY";
        for (picture, expected) in [
            (
                Picture::Background,
                "https://images.metahub.space/background/medium/tt1/img",
            ),
            (
                Picture::Logo,
                "https://images.metahub.space/logo/medium/tt1/img",
            ),
            (
                Picture::Thumbnail {
                    season: 2,
                    episode: 3,
                },
                "https://episodes.metahub.space/tt1/2/3/w780.jpg",
            ),
        ] {
            assert_eq!(
                picture.address(keyed, Some("tt1")).as_deref(),
                Some(expected)
            );
        }
    }
}
