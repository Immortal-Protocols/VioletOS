# The Cloud Run service (README.md). relay.py needs no image.
FROM rust:1.91.1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN cargo build --release --locked

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/chariot-relay /chariot-relay
ENTRYPOINT ["/chariot-relay"]
