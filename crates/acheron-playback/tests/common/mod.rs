//! Small generated media files, a fake HTTP source and helpers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, OnceLock};

use acheron_core::config::PlaybackConfig;
use acheron_core::playback::{ClientCapabilities, PlaybackInput, PlaybackRequest};
use acheron_core::ports::{MediaBody, Player};
use acheron_playback::FfmpegPlayer;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Response, StatusCode};
use futures_util::StreamExt;
use tempfile::TempDir;
use uuid::Uuid;

/// Change it together with the generated files.
const MEDIA_VERSION: &str = "media-2";

const SRT: &str = "1\n00:00:02,000 --> 00:00:04,000\ntwo\n\n\
    2\n00:00:12,000 --> 00:00:14,000\n<i>twelve</i>\n\n\
    3\n00:00:20,500 --> 00:00:22,000\ntwenty\n";

const CHAPTERS: &str = ";FFMETADATA1\n\
    [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=10000\ntitle=Intro\n\
    [CHAPTER]\nTIMEBASE=1/1000\nSTART=10000\nEND=30000\ntitle=Story\n";

pub struct Media {
    /// H.264 with B-frames and a keyframe every 3 s, German AC-3 5.1 and English AAC, English and
    /// forced German subtitles, two chapters, 30 s.
    pub mkv: PathBuf,
    /// H.264, AAC and a `mov_text` subtitle, 30 s.
    pub mp4: PathBuf,
    /// 10 bit HEVC marked as HDR10, 8 s.
    pub hevc: PathBuf,
}

/// `None` (with a message) without ffmpeg.
pub fn media() -> Option<&'static Media> {
    static MEDIA: OnceLock<Option<Media>> = OnceLock::new();
    MEDIA
        .get_or_init(|| {
            if Command::new("ffmpeg").arg("-version").output().is_err() {
                eprintln!("SKIPPED: ffmpeg is not installed");
                return None;
            }
            let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
            let dir = root.join(MEDIA_VERSION);
            if !dir.exists() {
                let work = tempfile::tempdir_in(root).unwrap();
                generate(work.path());
                // Another test process may have been faster.
                if std::fs::rename(work.path(), &dir).is_ok() {
                    let _ = work.keep();
                }
            }
            Some(Media {
                mkv: dir.join("a.mkv"),
                mp4: dir.join("a.mp4"),
                hevc: dir.join("hdr.mkv"),
            })
        })
        .as_ref()
}

fn generate(dir: &Path) {
    std::fs::write(dir.join("s.srt"), SRT).unwrap();
    std::fs::write(dir.join("c.txt"), CHAPTERS).unwrap();
    let run = |args: &str| {
        let output = Command::new("ffmpeg")
            .current_dir(dir)
            .args(["-nostdin", "-loglevel", "error", "-y"])
            .args(args.split_whitespace())
            .output()
            .unwrap();
        succeeded(&output);
    };
    run(
        "-f lavfi -i testsrc2=s=320x180:r=25:d=30 -f lavfi -i sine=440:d=30 \
         -f lavfi -i sine=880:d=30 -i s.srt -i c.txt \
         -map 0 -map 1 -map 2 -map 3 -map 3 -map_metadata 4 -map_chapters 4 \
         -c:v libx264 -preset veryfast -g 75 -bf 2 -pix_fmt yuv420p \
         -c:a:0 ac3 -ac:a:0 6 -c:a:1 aac -ac:a:1 2 -c:s:0 srt -c:s:1 ass \
         -metadata:s:a:0 language=ger -metadata:s:a:1 language=eng \
         -metadata:s:s:0 language=eng -metadata:s:s:1 language=ger \
         -disposition:a:0 default -disposition:a:1 0 -disposition:s:1 forced a.mkv",
    );
    run("-i a.mkv -map 0:v -map 0:a:1 -map 0:s:0 -c copy -c:s mov_text -movflags +faststart a.mp4");
    run(
        "-f lavfi -i testsrc2=s=320x180:r=25:d=8 -f lavfi -i sine=440:d=8 -c:v libx265 \
         -preset ultrafast -x265-params log-level=none:keyint=50:transfer=smpte2084:colorprim=bt2020:colormatrix=bt2020nc -pix_fmt yuv420p10le -c:a aac hdr.mkv",
    );
}

pub fn succeeded(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub struct Rig {
    pub player: FfmpegPlayer,
    pub cache: TempDir,
    pub shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

pub fn rig(change: impl FnOnce(&mut PlaybackConfig)) -> Rig {
    let cache = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut config = PlaybackConfig {
        cache_dir: cache.path().to_owned(),
        transcode_preset: "ultrafast".into(),
        ..PlaybackConfig::default()
    };
    change(&mut config);
    let (shutdown, stopped) = tokio::sync::oneshot::channel::<()>();
    let player = FfmpegPlayer::new(config, async move {
        if stopped.await.is_err() {
            std::future::pending::<()>().await;
        }
    })
    .unwrap();
    Rig {
        player,
        cache,
        shutdown: Some(shutdown),
    }
}

impl Rig {
    pub fn session_dirs(&self) -> usize {
        std::fs::read_dir(self.cache.path()).unwrap().count()
    }

    /// Loads the whole session like a player and stores it as `index.m3u8` with its segments.
    pub async fn download(&self, id: Uuid) -> TempDir {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let save = async |name: &str| {
            let (_, data) = read(self.player.hls("u", id, name).await.unwrap()).await;
            std::fs::write(dir.path().join(name), &data).unwrap();
            data
        };
        save("init.mp4").await;
        let mut loaded = 0;
        loop {
            let playlist = String::from_utf8(save("index.m3u8").await).unwrap();
            let names: Vec<&str> = playlist.lines().filter(|l| !l.starts_with('#')).collect();
            for name in &names[loaded..] {
                save(name).await;
            }
            loaded = names.len();
            if playlist.ends_with("#EXT-X-ENDLIST\n") {
                return dir;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
}

pub fn request(input: PlaybackInput) -> PlaybackRequest {
    PlaybackRequest {
        owner: "u".into(),
        input,
        announced_bytes: None,
        external_subtitles: vec![],
        capabilities: ClientCapabilities {
            video_codecs: vec!["h264".into()],
            audio_codecs: vec!["aac".into()],
            hdr: false,
            max_height: None,
        },
        start_secs: 0.0,
        audio_index: None,
        required_language: None,
        preferred_languages: vec![],
        max_height: None,
    }
}

pub async fn read(body: MediaBody) -> (u16, Vec<u8>) {
    let expected = body.content_length;
    let chunks: Vec<_> = body.body.map(Result::unwrap).collect().await;
    let data = chunks.concat();
    assert_eq!(expected, Some(data.len() as u64));
    (body.status, data)
}

/// Hash and time of every decoded picture.
pub fn frames(input: &Path) -> Vec<(String, f64)> {
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-i"])
        .arg(input)
        .args("-map 0:v:0 -fps_mode passthrough -enc_time_base 1:1000 -f framemd5 -".split(' '))
        .output()
        .unwrap();
    succeeded(&output)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let fields: Vec<&str> = l.split(',').map(str::trim).collect();
            (
                fields[5].to_owned(),
                fields[2].parse::<f64>().unwrap() / 1000.0,
            )
        })
        .collect()
}

pub fn ffprobe(input: &Path, entries: &str) -> String {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", entries, "-of", "csv=p=0"])
        .arg(input)
        .output()
        .unwrap();
    succeeded(&output)
}

pub const SECRET: &str = "secret-token";

/// An upstream with range support that wants a header and calls everything HTML.
pub struct Upstream {
    pub url: url::Url,
}

struct Served {
    files: HashMap<String, Vec<u8>>,
    /// Position in a file at which connections break; nothing after it can be read.
    breaks_at: usize,
}

impl Upstream {
    pub async fn start(files: &[(&str, Vec<u8>)], breaks_at: Option<usize>) -> Self {
        let served = Arc::new(Served {
            files: files
                .iter()
                .map(|(name, data)| (format!("/{name}"), data.clone()))
                .collect(),
            breaks_at: breaks_at.unwrap_or(usize::MAX),
        });
        let app = axum::Router::new().fallback(serve).with_state(served);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url: url.parse().unwrap(),
        }
    }

    pub fn input(&self, name: &str) -> PlaybackInput {
        PlaybackInput::Remote {
            url: self.link(name),
            headers: vec![("X-Token".into(), SECRET.into())],
        }
    }

    pub fn link(&self, name: &str) -> url::Url {
        self.url.join(name).unwrap()
    }
}

async fn serve(
    State(served): State<Arc<Served>>,
    uri: axum::http::Uri,
    headers: HeaderMap,
) -> Response<Body> {
    let refuse = |status| {
        Response::builder()
            .status(status)
            .body(Body::empty())
            .unwrap()
    };
    let Some(data) = served.files.get(uri.path()) else {
        return refuse(StatusCode::NOT_FOUND);
    };
    let is_media = uri.path() != "/s.srt";
    if is_media && headers.get("x-token").is_none_or(|t| t != SECRET) {
        return refuse(StatusCode::FORBIDDEN);
    }
    let size = data.len();
    let range = headers
        .get("range")
        .and_then(|r| r.to_str().ok()?.strip_prefix("bytes=")?.split_once('-'));
    let (start, end) = range.map_or((0, size), |(start, end)| {
        (
            start.parse().unwrap(),
            end.parse::<usize>().map_or(size, |e| (e + 1).min(size)),
        )
    });
    if start >= size {
        return Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header("content-range", format!("bytes */{size}"))
            .body(Body::empty())
            .unwrap();
    }
    if start >= served.breaks_at {
        return refuse(StatusCode::FORBIDDEN);
    }
    let mut chunks: Vec<std::io::Result<Vec<u8>>> = data[start..end.min(served.breaks_at)]
        .chunks(16 * 1024)
        .map(|chunk| Ok(chunk.to_vec()))
        .collect();
    if end > served.breaks_at {
        chunks.push(Err(std::io::Error::other("connection broken")));
    }
    let body = futures_util::stream::iter(chunks);
    let mut response = Response::builder()
        .status(if range.is_some() { 206 } else { 200 })
        .header("content-type", "text/html")
        .header("x-upstream", SECRET)
        .header("accept-ranges", "bytes")
        .header("content-length", end - start);
    if range.is_some() {
        response = response.header("content-range", format!("bytes {start}-{}/{size}", end - 1));
    }
    response.body(Body::from_stream(body)).unwrap()
}
