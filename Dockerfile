FROM node:22-alpine AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-alpine AS server
RUN apk add --no-cache build-base
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN cargo build --release --locked

FROM alpine:3
RUN adduser -D -u 10001 chickenwing && mkdir /data && chown chickenwing /data
COPY --from=server /src/target/release/chickenwing-server /usr/local/bin/
COPY --from=web /web/dist /usr/share/chickenwing
USER chickenwing
ENV CW_LISTEN=0.0.0.0:8080 CW_DB=/data/chickenwing.db CW_WEB=/usr/share/chickenwing
VOLUME /data
EXPOSE 8080
CMD ["chickenwing-server"]
