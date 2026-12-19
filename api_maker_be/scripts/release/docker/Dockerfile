# syntax=docker/dockerfile:1
# ======================================================================================================================
#  The official image of API Maker : savainfosystems/api-maker on Docker Hub, for linux/amd64 and
#  linux/arm64.
#
#  Built from the publish folder of a release (its build context) by scripts/release/docker/image.sh (release.sh runs it)
#  and pushed by publish-to-docker.sh : nothing is compiled here, the image takes the Linux release archives of the same
#  release, tar/api-maker-<version>-linux-<x64|arm64>.tar.gz, as they are.
#
#  /opt/api-maker      the program (api_maker_be), its admin panel, am_tools and the agents of the sandboxes : read only,
#                      the version of the image
#  /var/lib/api-maker  everything that must last (AM_HOME) : .env, uploads/, data/ (SQLite), backups/.
#                      Mount a folder of the server there, at the same path (API Maker hands the uploads folder to the
#                      containers of its sandboxes by its path)
#
#  A new version is a new image : docker compose pull && docker compose up -d. The data stays where it is ; the files of
#  SQLite are copied into backups/ before another version opens them (docker-entrypoint.sh).
#
#  Besides the program : the certificates of the authorities (API Maker reaches npm and git hosts over HTTPS), the time
#  zones, procps, busybox, tini, the docker command line (to look at the sandboxes from inside the container ; API Maker
#  Launchpad stops them with it when the app is gone), and the ssh client of OpenSSH (git over SSH).
# ======================================================================================================================
ARG DEBIAN=debian:trixie-slim
ARG DOCKER_CLI=docker:28-cli

# ---- The Linux release archive of each processor, unpacked into /api-maker (ADD unpacks a local tar.gz)
FROM scratch AS archive-amd64
ARG VERSION
ADD tar/api-maker-${VERSION}-linux-x64.tar.gz /

FROM scratch AS release-amd64
ARG VERSION
COPY --from=archive-amd64 /api-maker-${VERSION}-linux-x64/ /api-maker/

FROM scratch AS archive-arm64
ARG VERSION
ADD tar/api-maker-${VERSION}-linux-arm64.tar.gz /

FROM scratch AS release-arm64
ARG VERSION
COPY --from=archive-arm64 /api-maker-${VERSION}-linux-arm64/ /api-maker/

# (only the stage of the processor being built is built : a release of one processor needs one archive)
FROM release-${TARGETARCH} AS release

FROM ${DOCKER_CLI} AS docker-cli

# ---- The image
FROM ${DEBIAN}

# The packages first : they change with Debian, not with API Maker, so a new release reuses this layer.
ARG DEBIAN_FRONTEND=noninteractive
RUN set -eux; \
    apt-get update; \
    apt-get install -y --no-install-recommends \
        ca-certificates tzdata tzdata-legacy procps busybox tini openssh-client; \
    rm -rf /var/lib/apt/lists/*

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=release /api-maker/ /opt/api-maker/
COPY --chmod=755 docker/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh

ARG VERSION
ARG CREATED=""
ARG REVISION=""
ARG REPOSITORY=savainfosystems/api-maker

# AM_DOCKER_IMAGE : the engine refuses to update itself from its admin panel (a new version is a new image) and says
# which image runs. AM_HOME : the folder of what lasts.
ENV PATH="${PATH}:/opt/api-maker" \
    AM_HOME=/var/lib/api-maker \
    AM_DOCKER_IMAGE="${REPOSITORY}:${VERSION}"

LABEL org.opencontainers.image.title="API Maker" \
      org.opencontainers.image.description="API Maker : the open source Supabase alternative, written in Rust. A self-hosted backend, plus REST APIs for your databases." \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.created="${CREATED}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.url="https://apimaker.dev" \
      org.opencontainers.image.documentation="https://docs.apimaker.dev/v4/docs/getting-started/install-with-docker.html" \
      org.opencontainers.image.source="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker" \
      org.opencontainers.image.vendor="SAVA INFO SYSTEMS PRIVATE LIMITED" \
      org.opencontainers.image.authors="SAVA Info Systems Pvt. Ltd. <savainfosystems4@gmail.com>" \
      org.opencontainers.image.licenses="Apache-2.0" \
      org.opencontainers.image.base.name="docker.io/library/debian:trixie-slim"

WORKDIR /var/lib/api-maker
# The APIs and the web sockets, the admin panel (on the network of the server : network_mode host).
EXPOSE 38246 4626
# tini : signals go to every process of API Maker (-g : its workers too), what ends is reaped (-s : also under
# `docker run --init`).
ENTRYPOINT ["tini", "-s", "-g", "--", "docker-entrypoint.sh"]
CMD []
