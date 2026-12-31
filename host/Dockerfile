# The game server on its own, for a rented machine. `make host-package` builds it.
# The compiler runs on this computer's own processor and writes code for the host's, which is
# many times quicker than emulating the host.
FROM --platform=$BUILDPLATFORM rust:1-trixie AS build
ARG TARGETARCH
WORKDIR /src
RUN case "$TARGETARCH" in \
      amd64) echo x86_64-unknown-linux-gnu gcc-x86-64-linux-gnu libc6-dev-amd64-cross ;; \
      arm64) echo aarch64-unknown-linux-gnu gcc-aarch64-linux-gnu libc6-dev-arm64-cross ;; \
      *) echo "no build for $TARGETARCH" >&2; exit 1 ;; \
    esac > /arch \
    && read -r target gcc libc < /arch \
    && rustup target add "$target" \
    && if [ "$(dpkg --print-architecture)" != "$TARGETARCH" ]; then \
         apt-get update && apt-get install -y --no-install-recommends "$gcc" "$libc" \
         && rm -rf /var/lib/apt/lists/*; \
       fi
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=meld-target-$TARGETARCH,target=/src/target \
    read -r target _ < /arch \
    && cargo build --release --locked -p meld-server --target "$target" \
    && cp "target/$target/release/meld-server" /meld-server

FROM debian:trixie-slim
RUN useradd --system --no-create-home meld
COPY --from=build /meld-server /usr/local/bin/meld-server
USER meld
ENV MELD_ADDR=0.0.0.0:8080 RUST_LOG=info
EXPOSE 8080
HEALTHCHECK --interval=30s --start-period=60s --start-interval=1s --timeout=5s CMD \
  ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8080 && printf 'GET /v1/healthz HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q ' 200 ' <&3"]
CMD ["meld-server"]
