FROM rust:latest AS b

WORKDIR /builder/
COPY . .
RUN cargo install --path . --root artifact/

FROM debian:latest AS thing
COPY --from=b /builder/artifact/bin/* /usr/bin/
RUN apt update && apt upgrade --yes && apt install --yes --no-install-recommends openssh-server ca-certificates

ENTRYPOINT ["/usr/bin/set_up"]
