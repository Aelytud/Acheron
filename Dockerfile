# syntax=docker/dockerfile:1.7
# Standard Kronos server image (source: KronosUI/template). One deviation: Acheron starts ffmpeg and
# ffprobe, so both are copied in as static binaries. The base stays distroless.
ARG APP=acheron

# mwader/static-ffmpeg 9.1-1, amd64 (GPL build with x264, zimg and OpenSSL).
FROM docker.io/mwader/static-ffmpeg@sha256:caab411d354b87cf34e1dbf6c4b721fd9cf9a2a3bbc9c5762b2bf40469c42262 AS ffmpeg

FROM rust:1.100-bookworm AS build
ARG APP
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin ${APP} \
 && install -D target/release/${APP} /out/app

FROM gcr.io/distroless/cc-debian12:nonroot
ARG APP
COPY --from=ffmpeg /ffmpeg /ffprobe /usr/local/bin/
COPY --from=build /out/app /usr/local/bin/app
ENV ACHERON_CONFIG=/etc/acheron/acheron.yaml
USER 65532:65532
EXPOSE 8080 9090
ENTRYPOINT ["/usr/local/bin/app"]
CMD ["serve"]
