FROM rust:1.91.1-bookworm@sha256:c1e5f19e773b7878c3f7a805dd00a495e747acbdc76fb2337a4ebf0418896b33
ENV CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH=0 TZ=UTC LC_ALL=C.UTF-8 \
    CC_aarch64_unknown_linux_musl=gcc AR_aarch64_unknown_linux_musl=ar \
    HOME=/work TMPDIR=/work PYTHONDONTWRITEBYTECODE=1
WORKDIR /work
RUN rustup target add aarch64-unknown-linux-musl
COPY . /sdk
# Only the trusted SDK and its locked registry inputs are present while online.
RUN python3 -I /sdk/tools/store-builder/compile_app.py fetch
USER 65534:65534
ENTRYPOINT ["python3", "-I", "/sdk/tools/store-builder/compile_app.py"]
