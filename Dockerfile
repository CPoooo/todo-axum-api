FROM rust:1.97-slim-trixie AS build
WORKDIR /app
COPY . .
RUN cargo build --release --locked

FROM debian:trixie-slim
COPY --from=build /app/target/release/todo-axum-api /usr/local/bin/
USER nobody
EXPOSE 3000
CMD ["todo-axum-api"]
