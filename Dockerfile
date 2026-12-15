# Bus Manager dedicated server.
#   docker build -t busmanager-server .
#   docker run -d -p 26500:26500 -e BM_PASSWORD=secret --name bm busmanager-server
# Console: `docker attach bm` needs -i on run (docker run -di ...); stop with `docker stop bm`.

FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p busmanager-server

FROM debian:bookworm-slim
# A normal user: the server never needs root.
RUN useradd --system --create-home --uid 10001 busmanager
COPY --from=build /src/target/release/busmanager-server /usr/local/bin/busmanager-server
RUN mkdir /data && chown busmanager /data
USER busmanager
WORKDIR /home/busmanager
ENV BM_PORT=26500 BM_DATA=/data
VOLUME /data
EXPOSE 26500/tcp
STOPSIGNAL SIGTERM
ENTRYPOINT ["busmanager-server"]
