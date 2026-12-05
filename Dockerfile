FROM rust:1.93-slim-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install --no-install-recommends -y ca-certificates mpv yt-dlp \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 10001 termplay \
    && mkdir -p /music \
    && chown termplay:termplay /music

COPY --from=builder /app/target/release/termplay /usr/local/bin/termplay

ENV TERM=xterm-256color
ENV TERMPLAY_MUSIC_DIR=/music
VOLUME ["/music"]
WORKDIR /home/termplay
USER termplay

ENTRYPOINT ["termplay"]
