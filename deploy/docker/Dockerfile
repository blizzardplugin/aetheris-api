# Build independente do binário/glibc da máquina de desenvolvimento.
FROM rust:1.99.0-bookworm AS build
ENV CARGO_BUILD_JOBS=3
# Uma camada de build evita duplicar a toolchain em drivers Docker sem copy-on-write.
# Autoridade pública opcional do proxy de build. Nunca desabilita validação TLS.
RUN --mount=type=bind,target=/build-context,readonly \
    --mount=type=secret,id=build_ca,required=false \
    --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/aetheris/target,sharing=locked \
    mkdir -p /src/aetheris && cp -a /build-context/. /src/aetheris/ && cd /src/aetheris \
    && if [ -f /run/secrets/build_ca ]; then \
      export CARGO_HTTP_CAINFO=/run/secrets/build_ca; \
    fi \
    && \
    # Verifica a toolchain existente sem baixar novamente pelo alias stable.
    test "$(rustc +1.99.0 --version | cut -d' ' -f2)" = "1.99.0" \
    # A cópia preserva mtimes que podem anteceder o artefato do cache compartilhado.
    # Atualiza fontes locais para impedir reuse de código anterior; dependências mantêm cache.
    && find crates apps -type f -name '*.rs' -exec touch {} + \
    && cargo +1.99.0 build --locked --release -p aetheris-server -p aetheris-cli -p aetheris-lua-worker \
    && mkdir -p /out && cp target/release/aetheris-server target/release/aetheris-cli target/release/aetheris-lua-worker /out/ \
    && export RUSTUP_TOOLCHAIN=1.99.0 \
    && python3 -c 'import sys; from pathlib import Path; sys.path.insert(0,"scripts"); from package_release import notices; p=Path("/out/notices"); p.mkdir(); notices(p,"x86_64-unknown-linux-gnu")'

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 aetheris \
    && useradd --uid 1000 --gid aetheris --home-dir /srv/aetheris --create-home aetheris
WORKDIR /srv/aetheris
ARG RELEASE_VERSION=dev
ARG SOURCE_REVISION=unknown
ARG SOURCE_FINGERPRINT=unknown
LABEL org.opencontainers.image.title="Aetheris Enterprise" \
      org.opencontainers.image.version="$RELEASE_VERSION" \
      org.opencontainers.image.revision="$SOURCE_REVISION" \
      io.aetheris.source-fingerprint="$SOURCE_FINGERPRINT" \
      org.opencontainers.image.source="https://github.com/blizzardplugin/aetheris-api" \
      org.opencontainers.image.licenses="LicenseRef-Aetheris-Proprietary"
COPY --from=build /out/aetheris-server /usr/local/bin/aetheris-server
COPY --from=build /out/aetheris-cli /usr/local/bin/aetheris-cli
COPY --from=build /out/aetheris-lua-worker /usr/local/bin/aetheris-lua-worker
COPY --from=build /out/notices /usr/share/doc/aetheris
COPY --chmod=0644 LICENSE /usr/share/doc/aetheris/LICENSE
COPY --chown=aetheris:aetheris config ./config
COPY --chown=aetheris:aetheris plugins ./plugins
COPY --chown=aetheris:aetheris scripts/pterodactyl.sh ./pterodactyl.sh
RUN mkdir data /home/container && chown aetheris:aetheris data /home/container \
    && chmod 755 /usr/local/bin/aetheris-server /usr/local/bin/aetheris-cli /usr/local/bin/aetheris-lua-worker pterodactyl.sh
USER aetheris:aetheris
ENV RUST_LOG=info
EXPOSE 19132/udp
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=10s --timeout=2s --start-period=10s --retries=3 \
    CMD curl --fail --silent http://127.0.0.1:9090/ready || exit 1
ENTRYPOINT ["/usr/local/bin/aetheris-server"]
CMD ["--config", "config/server.toml", "--no-console"]
