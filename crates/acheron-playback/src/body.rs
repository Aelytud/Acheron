//! Response bodies.

use std::io::SeekFrom;
use std::path::Path;

use acheron_core::ports::MediaBody;
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

const CHUNK: usize = 128 * 1024;

pub type ByteStream = BoxStream<'static, std::io::Result<Bytes>>;

pub fn text(content_type: &str, content: String) -> MediaBody {
    MediaBody {
        status: 200,
        content_type: content_type.to_owned(),
        content_length: Some(content.len() as u64),
        content_range: None,
        accept_ranges: false,
        body: stream::once(async move { Ok(Bytes::from(content)) }).boxed(),
    }
}

/// 416 for a file of `size` bytes, if that is known.
pub fn unsatisfiable(content_type: &str, size: Option<u64>) -> MediaBody {
    MediaBody {
        status: 416,
        content_type: content_type.to_owned(),
        content_length: Some(0),
        content_range: size.map(|size| format!("bytes */{size}")),
        accept_ranges: true,
        body: stream::empty().boxed(),
    }
}

pub async fn whole_file(path: &Path, content_type: &str) -> std::io::Result<MediaBody> {
    let file = File::open(path).await?;
    let length = file.metadata().await?.len();
    Ok(MediaBody {
        status: 200,
        content_type: content_type.to_owned(),
        content_length: Some(length),
        content_range: None,
        accept_ranges: false,
        body: section(file, 0, length).await?,
    })
}

/// `length` bytes from `start`.
pub async fn section(mut file: File, start: u64, length: u64) -> std::io::Result<ByteStream> {
    file.seek(SeekFrom::Start(start)).await?;
    let reader = file.take(length);
    Ok(stream::try_unfold(reader, |mut reader| async move {
        let mut chunk = BytesMut::with_capacity(CHUNK);
        let read = reader.read_buf(&mut chunk).await?;
        Ok((read > 0).then(|| (chunk.freeze(), reader)))
    })
    .boxed())
}
