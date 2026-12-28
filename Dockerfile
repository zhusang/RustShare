ARG RUST_IMAGE=rust:1.91.0-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim
FROM ${RUST_IMAGE} AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock build.rs ./
COPY src/ src/
COPY web/ web/
RUN cargo test --locked --release && cargo build --locked --release

FROM ${RUNTIME_IMAGE}
RUN mkdir -p /config /data && chown 1000:1000 /config /data
COPY --from=builder /build/target/release/RustShare /usr/local/bin/rustshare
COPY THIRD-PARTY-NOTICES.txt /usr/share/doc/rustshare/
USER 1000:1000
EXPOSE 8787
ENTRYPOINT ["rustshare"]
CMD ["serve"]
