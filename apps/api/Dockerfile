# syntax=docker/dockerfile:1.21@sha256:27f9262d43452075f3c410287a2c43f5ef1bf7ec2bb06e8c9eeb1b8d453087bc
# One image with the server, the web app it serves and the MCP program. Build it from the
# repository root:
#   docker build -f apps/api/Dockerfile -t fairshare .

# Base images are pinned by digest. Dependabot proposes new ones.
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS web
# The Flutter release named in .flutter-version, which CI uses too. This is that archive's sha256
# in Flutter's releases_linux.json: change both together.
ARG FLUTTER_SHA256=4ad17fc8462fbcef2ba19ff4a78c0a16b7147fde1add8578e267ea62cdb92678
COPY .flutter-version /tmp/flutter-version
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl git unzip xz-utils \
    && rm -rf /var/lib/apt/lists/* \
    && curl -fsSL -o /tmp/flutter.tar.xz "https://storage.googleapis.com/flutter_infra_release/releases/stable/linux/flutter_linux_$(cat /tmp/flutter-version)-stable.tar.xz" \
    && echo "${FLUTTER_SHA256}  /tmp/flutter.tar.xz" | sha256sum -c - \
    && tar -xJf /tmp/flutter.tar.xz -C /opt \
    && rm /tmp/flutter.tar.xz \
    && git config --global --add safe.directory /opt/flutter
ENV PATH="/opt/flutter/bin:${PATH}"
RUN flutter config --no-analytics --enable-web && flutter precache --web
WORKDIR /app
# The manifests alone first, so the downloads are cached.
COPY pubspec.yaml pubspec.lock ./
COPY packages/ledger/pubspec.yaml packages/ledger/
COPY packages/client/pubspec.yaml packages/client/
COPY packages/vault/pubspec.yaml packages/vault/
COPY apps/apk/pubspec.yaml apps/apk/
COPY apps/ios/pubspec.yaml apps/ios/
COPY apps/web/pubspec.yaml apps/web/
RUN flutter pub get --enforce-lockfile
COPY packages/ledger packages/ledger
COPY packages/client packages/client
COPY packages/vault packages/vault
COPY apps/web apps/web
RUN cd apps/web && flutter build web --release --no-web-resources-cdn

# The pinned Rust image brings the C compiler, linker, and CA bundle, so nothing is installed here.
FROM rust:1.100.1-alpine@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32 AS build
SHELL ["/bin/ash", "-eo", "pipefail", "-c"]
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY apps/api/ apps/api/
COPY apps/mcp/ apps/mcp/
COPY packages/ packages/
COPY scripts/release/notices.sh scripts/release/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    target="$(rustc -vV | sed -n 's/^host: //p')" \
    && RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked --target "$target" \
        -p fairshare-api --no-default-features --features methods -p fairshare-mcp-stdio \
        --bin server --bin fairshare-mcp \
    && rustup target add wasm32-unknown-unknown \
    && cargo build --release --locked --target wasm32-unknown-unknown -p fairshare-vault \
    && mkdir -p /out/bin /out/data \
    && cp "target/$target/release/server" "target/$target/release/fairshare-mcp" /out/bin/ \
    && cp target/wasm32-unknown-unknown/release/fairshare_vault.wasm /out/vault.wasm \
    && sh scripts/release/notices.sh /out/THIRD_PARTY_NOTICES.txt \
    && for file in /out/bin/*; do \
        readelf -l -d "$file" > /tmp/elf; \
        if grep -Eq 'INTERP|NEEDED' /tmp/elf; then echo "$file is not static" >&2; exit 1; fi; \
    done

FROM scratch
COPY --from=build --chmod=0555 /out/bin/ /usr/local/bin/
COPY --from=build /out/THIRD_PARTY_NOTICES.txt /usr/share/doc/fairshare/
COPY LICENSE /usr/share/doc/fairshare/
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=web /app/apps/web/build/web /srv/web
# The web app's encryption module, which scripts/build-vault.sh builds elsewhere.
COPY --from=build --chmod=0444 /out/vault.wasm /srv/web/vault.wasm
# Docker creates a new volume with the owner this folder has.
COPY --from=build --chown=10001:10001 /out/data /data

USER 10001:10001
ENV HOST=0.0.0.0 PORT=3000 WEB_DIR=/srv/web DATA_DIR=/data
VOLUME ["/data"]
EXPOSE 3000
# The image has no shell, so the server asks itself.
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --start-interval=2s \
    CMD ["/usr/local/bin/server", "health"]
ENTRYPOINT ["/usr/local/bin/server"]
