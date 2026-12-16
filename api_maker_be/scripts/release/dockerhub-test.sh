#!/usr/bin/env bash
# ======================================================================================================================
#  A test of publishing to Docker Hub, before a release is published there : a very small image (one file of a few
#  bytes, FROM scratch) is pushed for linux/amd64 and linux/arm64 the way publish-to-docker.sh pushes API Maker (buildx,
#  one tag for both processors, an SBOM and a provenance), read back from Docker Hub, then removed : the repository
#  of the test goes, nothing stays on Docker Hub or in Docker.
#
#      DOCKERHUB_TOKEN=<token> bash scripts/release/dockerhub-test.sh
#
#  DOCKERHUB_TOKEN     a personal access token of Docker Hub (Account settings → Personal access tokens) with Read,
#                      Write, Delete. Asked for (not shown) when not given.
#  DOCKERHUB_USERNAME  the account, savainfosystems by default
#  --repository=<namespace>/<name>   the repository of the test (<account>/api-maker-dockerhub-test) : made by the push,
#                                    removed at the end. Never the repository of API Maker itself.
#  --keep              leaves the test image on Docker Hub (to look at it) ; the next run removes it
#
#  Your own login of Docker (~/.docker) is not touched : the test logs in in a folder of its own, with a builder of its
#  own, both removed at the end. It also says whether savainfosystems/api-maker is there and public (what API Maker
#  Launchpad pulls), without changing it. Needs Docker with buildx, curl, Python 3.
# ======================================================================================================================
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
user="${DOCKERHUB_USERNAME:-savainfosystems}"
repository=""
keep=0
for argument in "$@"; do
    case "$argument" in
        --repository=*) repository="${argument#*=}" ;;
        --keep) keep=1 ;;
        -h | --help) sed -n '2,/^# ====/p' "$0" | sed '$d'; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
repository="${repository:-$user/api-maker-dockerhub-test}"
namespace="${repository%%/*}"
name="${repository#*/}"
product="${AM_DOCKER_REPOSITORY:-savainfosystems/api-maker}"

step() { printf '\n\033[36m━━━━ %s\033[0m\n' "$*"; }
ok() { printf '\033[32m✔\033[0m %s\n' "$*"; }
fail() { printf '\n\033[31m✖  %s\033[0m\n' "$*" >&2; exit 1; }

[ "$repository" != "$product" ] || fail "--repository : the test removes its repository at the end, never $product"
case "$repository" in */*) ;; *) fail "--repository : <namespace>/<name>, not $repository" ;; esac
command -v python3 >/dev/null || fail "Python 3 is needed"
command -v curl >/dev/null || fail "curl is needed"
command -v docker >/dev/null && docker info >/dev/null 2>&1 || fail "Docker does not answer : start it"
docker buildx version >/dev/null 2>&1 || fail "docker buildx is needed (Docker Desktop, OrbStack and docker-ce have it)"
# shellcheck source=docker/hub.sh
source "$here/docker/hub.sh"

if [ -z "${DOCKERHUB_TOKEN:-}" ]; then
    [ -t 0 ] || fail "DOCKERHUB_TOKEN is needed (a personal access token of Docker Hub : Read, Write, Delete)"
    printf 'Personal access token of Docker Hub for %s (Read, Write, Delete ; not shown) : ' "$user"
    read -rs DOCKERHUB_TOKEN
    echo
fi
[ -n "$DOCKERHUB_TOKEN" ] || fail "no token"

work="$(mktemp -d "${TMPDIR:-/tmp}/dockerhub-test.XXXXXX")"
chmod 700 "$work"
hub_init "$work/hub"
builder="dockerhub-test-$$"
tag="test-$(date -u +%Y%m%d-%H%M%S)"
pushed=0
removed=0

# remove_repository : the repository of the test goes, then Docker Hub is asked until it has it no more.
remove_repository() {
    local tries=0
    hub_call DELETE "/v2/repositories/$namespace/$name/"
    case "$hub_status" in
        200 | 202 | 204) ;;
        404) ok "$repository is not on Docker Hub"; return 0 ;;
        *)
            echo "✖ Docker Hub did not remove $repository (HTTP $hub_status) : $(hub_json 'data.get("message") or data.get("detail") or ""')" >&2
            echo "   The token needs Read, Write, Delete. Remove it by hand : https://hub.docker.com/repository/docker/$repository/settings" >&2
            return 1
            ;;
    esac
    while [ $tries -lt 15 ]; do
        hub_call GET "/v2/repositories/$namespace/$name/"
        if [ "$hub_status" = 404 ]; then
            ok "$repository is removed from Docker Hub"
            return 0
        fi
        tries=$((tries + 1))
        sleep 2
    done
    ok "Docker Hub removes $repository (it may still list it for a few seconds)"
}

cleanup() {
    local code=$?
    trap - EXIT
    if [ "$pushed" = 1 ] && [ "$removed" = 0 ] && [ "$keep" = 0 ] && [ -n "$hub_token" ]; then
        echo "Removing $repository from Docker Hub…"
        remove_repository || true
    fi
    if [ -n "${DOCKER_CONFIG:-}" ]; then
        docker buildx rm --force "$builder" >/dev/null 2>&1 || true
        docker rmi "$repository:$tag" >/dev/null 2>&1 || true
    fi
    rm -rf "$work"
    exit "$code"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

step "Docker Hub : the token of $user"
hub_login "$user" "$DOCKERHUB_TOKEN" || fail "Docker Hub refused the token of $user (HTTP $hub_status) : $(hub_json 'data.get("message") or data.get("detail") or ""')"
ok "Docker Hub knows the token of $user"
# A test image left by a run with --keep (or one which stopped) goes first.
hub_call GET "/v2/repositories/$namespace/$name/"
if [ "$hub_status" = 200 ]; then
    echo "$repository is there from an earlier test : removing it first"
    remove_repository
fi

step "Docker : a login and a builder of the test alone ($work)"
mkdir -p "$work/docker" "$work/image"
# The engine of the context in use (OrbStack, Docker Desktop…) : the folder of the test has no contexts of its own.
if [ -z "${DOCKER_HOST:-}" ]; then
    DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}' 2>/dev/null || true)"
    if [ -n "$DOCKER_HOST" ]; then export DOCKER_HOST; else unset DOCKER_HOST; fi
fi
export DOCKER_CONFIG="$work/docker"
printf '{}\n' >"$DOCKER_CONFIG/config.json"
printf '%s' "$DOCKERHUB_TOKEN" | docker login --username "$user" --password-stdin docker.io >/dev/null \
    || fail "docker login refused the token of $user"
ok "docker login $user (in the folder of the test)"
docker buildx create --name "$builder" --driver docker-container >/dev/null
docker buildx inspect "$builder" --bootstrap >/dev/null
ok "builder $builder (docker-container)"

step "A very small image : $repository:$tag"
printf 'API Maker : a test of Docker Hub, %s\n' "$(date -u '+%Y-%m-%d %H:%M:%S UTC')" >"$work/image/hello.txt"
cat >"$work/image/Dockerfile" <<'EOF'
FROM scratch
COPY hello.txt /hello.txt
LABEL org.opencontainers.image.title="API Maker Docker Hub test" \
      org.opencontainers.image.description="A test of publishing : removed right after it was pushed." \
      org.opencontainers.image.vendor="SAVA INFO SYSTEMS PRIVATE LIMITED"
EOF
pushed=1
docker buildx build --builder "$builder" --progress=plain --platform linux/amd64,linux/arm64 \
    --sbom=true --provenance=mode=max --tag "$repository:$tag" --push "$work/image"
ok "pushed $repository:$tag"

step "Read back from Docker Hub"
docker buildx imagetools inspect "$repository:$tag" | sed -n '1,16p'
tries=0
until hub_call GET "/v2/repositories/$namespace/$name/tags/$tag/" && [ "$hub_status" = 200 ]; do
    tries=$((tries + 1))
    [ $tries -lt 10 ] || fail "Docker Hub does not list $repository:$tag (HTTP $hub_status)"
    sleep 2
done
ok "Docker Hub lists $repository:$tag : $(hub_json '", ".join(sorted(i.get("os", "?") + "/" + i.get("architecture", "?") for i in data.get("images", []) if i.get("os") != "unknown"))'), $(hub_json 'sum(i.get("size", 0) for i in data.get("images", []))') bytes"
arch="$(docker info --format '{{.Architecture}}' | sed 's/x86_64/amd64/; s/aarch64/arm64/')"
docker pull -q --platform "linux/$arch" "$repository:$tag" >/dev/null
ok "docker pull $repository:$tag (linux/$arch)"
docker rmi "$repository:$tag" >/dev/null 2>&1 || true

if [ "$keep" = 1 ]; then
    step "Kept on Docker Hub (--keep) : https://hub.docker.com/r/$repository/tags"
else
    step "Removing $repository from Docker Hub"
    remove_repository
    removed=1
fi

step "The repository of API Maker : $product"
hub_call GET "/v2/repositories/${product%%/*}/${product#*/}/"
case "$hub_status" in
    404) echo "  $product is not on Docker Hub yet : the first ./publish-to-docker.sh makes it. Make it public then (Launchpad pulls without logging in)." ;;
    200)
        listed="$(hub_tags "${product%%/*}" "${product#*/}" | head -n 8 | tr '\n' ' ')"
        if [ "$(hub_json 'data.get("is_private")')" = True ]; then
            echo "  ⚠️  $product is private : make it public, API Maker Launchpad pulls without logging in : https://hub.docker.com/repository/docker/$product/settings"
        else
            ok "$product is public. Tags : ${listed:-none}"
        fi
        ;;
    *) echo "  $product : Docker Hub answered HTTP $hub_status" ;;
esac

printf '\n\033[1;32m✔ Docker Hub works : %s can push for linux/amd64 and linux/arm64 with buildx, and remove.\033[0m\n' "$user"
