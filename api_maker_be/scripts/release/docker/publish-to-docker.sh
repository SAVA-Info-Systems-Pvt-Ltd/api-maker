#!/usr/bin/env bash
# Publishes the Docker image of this release of API Maker v4 to Docker Hub (savainfosystems/api-maker), for linux/amd64
# and linux/arm64 under one tag, with its SBOM and its provenance, and the tags of its version.
#
#     ./publish-to-docker.sh                  publish
#     ./publish-to-docker.sh --dry-run        the tags it would set, the image built as it would be pushed : nothing sent
#     ./publish-to-docker.sh --readme         also the page of the repository on Docker Hub, from docker/README.md
#                                             (DOCKERHUB_TOKEN : a personal access token, Read & Write)
#     ./publish-to-docker.sh --tags=4.6.0,4.6 these tags instead of the ones worked out
#     ./publish-to-docker.sh --repository=<namespace>/<name>   another repository (AM_DOCKER_REPOSITORY)
#
# Tags : 4.6.0 always ; 4.6, 4 and latest when no newer release of theirs is on Docker Hub (a fix of an older line
# moves only its own). A prerelease 4.7.0-beta.1 : its tag, and beta (rc, alpha… : the first word after "-") when it is
# the newest one of that word ; never latest.
#
# Log in first : docker login -u savainfosystems (the password : a personal access token of Docker Hub), or give
# DOCKERHUB_USERNAME and DOCKERHUB_TOKEN. The image is the one release.sh built (docker/image.json) : pushed from
# docker/cache, its steps are not run again. A version Docker Hub has already is never pushed again : only its other tags
# are set, so a publish which stopped half way is finished by running this again.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dry=0
readme=0
tags=""
repository="${AM_DOCKER_REPOSITORY:-}"
builder="${AM_DOCKER_BUILDER:-api-maker-release}"
for argument in "$@"; do
    case "$argument" in
        --dry-run) dry=1 ;;
        --readme) readme=1 ;;
        --tags=*) tags="${argument#*=}" ;;
        --repository=*) repository="${argument#*=}" ;;
        -h | --help) sed -n '2,21p' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
fail() { printf '✖  %s\n' "$*" >&2; exit 1; }
command -v python3 >/dev/null || fail "Python 3 is needed"
command -v curl >/dev/null || fail "curl is needed"
command -v docker >/dev/null && docker info >/dev/null 2>&1 || fail "Docker does not answer : start it"
docker buildx version >/dev/null 2>&1 || fail "docker buildx is needed"
image_json="$here/docker/image.json"
[ -f "$image_json" ] || fail "no docker/image.json : the image of this release was not built. Build it : bash <this repository>/scripts/release/docker/image.sh --out=$here"
# shellcheck source=hub.sh
source "$here/docker/hub.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/publish-to-docker.XXXXXX")"
trap 'rm -rf "$work"' EXIT
hub_init "$work"

# What release.sh built : the repository, the version, the processors, the digest, the arguments of the build.
version="" platforms="" built_digest="" build_args=()
said="$(python3 - "$image_json" "$repository" <<'PYTHON'
import json, shlex, sys
image = json.load(open(sys.argv[1]))
repository = sys.argv[2] or image["repository"]
print("repository=" + shlex.quote(repository))
print("version=" + shlex.quote(image["version"]))
print("platforms=" + shlex.quote(",".join(image["platforms"])))
print("built_digest=" + shlex.quote(image.get("digest", "")))
arguments = []
for key, value in image["buildArgs"].items():
    if key == "REPOSITORY":
        value = repository
    arguments += ["--build-arg", key + "=" + value]
print("build_args=(" + " ".join(shlex.quote(argument) for argument in arguments) + ")")
PYTHON
)" || fail "docker/image.json can not be read"
eval "$said"
case ",$platforms," in
    *,linux/amd64,*linux/arm64,* | *,linux/arm64,*linux/amd64,*) ;;
    *) fail "the image of $version is built for $platforms : a release to publish has linux/amd64 and linux/arm64 (release.sh builds both)" ;;
esac
namespace="${repository%%/*}"
name="${repository#*/}"

# ---- The tags : from the versions Docker Hub has
have="$(hub_tags "$namespace" "$name")" || fail "Docker Hub did not list the tags of $repository (HTTP $(cat "$work/status" 2>/dev/null)) : $(cat "$work/curl.err" 2>/dev/null)"
published=0
if grep -qxF "$version" <<<"$have"; then published=1; fi
if [ -z "$tags" ]; then
    tags="$(printf '%s\n' "$have" | python3 -c '
import re, sys
version = sys.argv[1]
VERSION = re.compile(r"^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$")

def key(text):
    """The order of semantic versions : 4.10.0 after 4.9.0, a prerelease before its release."""
    main, _, pre = text.partition("-")
    numbers = tuple(int(part) for part in main.split("."))
    if not pre:
        return numbers, (1,)
    return numbers, (0,) + tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split("."))

def word(text):
    first = text.split("-", 1)[1].split(".")[0]
    return "next" if first.isdigit() else first

versions = [line.strip() for line in sys.stdin if VERSION.match(line.strip())]
tags = [version]
if "-" not in version:
    major, minor, _ = version.split(".")
    stable = [v for v in versions if "-" not in v]
    newer = lambda prefix: any(key(v) > key(version) for v in stable if v.startswith(prefix))
    if not newer(major + "." + minor + "."):
        tags.append(major + "." + minor)
    if not newer(major + "."):
        tags.append(major)
    if not newer(""):
        tags.append("latest")
else:
    same = [v for v in versions if "-" in v and word(v) == word(version)]
    if not any(key(v) > key(version) for v in same):
        tags.append(word(version))
print(",".join(tags))' "$version")" || fail "the tags of $version could not be worked out"
fi
[ -n "$tags" ] || fail "no tags"
references=()
for tag in ${tags//,/ }; do references+=("$repository:$tag"); done
echo "API Maker $version → Docker Hub $repository : ${tags//,/, } ($platforms)"

# ---- Logged in to Docker Hub (docker login, or DOCKERHUB_TOKEN)
logged_in() {
    python3 - <<'PYTHON'
import json, os, subprocess, sys
folder = os.environ.get("DOCKER_CONFIG") or os.path.join(os.path.expanduser("~"), ".docker")
try:
    config = json.load(open(os.path.join(folder, "config.json")))
except (OSError, ValueError):
    sys.exit(1)
servers = ("https://index.docker.io/v1/", "index.docker.io", "docker.io", "registry-1.docker.io")
if any(server in config.get("auths", {}) and config["auths"][server].get("auth") for server in servers):
    sys.exit(0)
helper = next((config.get("credHelpers", {})[server] for server in servers if server in config.get("credHelpers", {})),
              config.get("credsStore"))
if not helper:
    sys.exit(1)
try:
    listed = json.loads(subprocess.run(["docker-credential-" + helper, "list"], capture_output=True, text=True, timeout=20).stdout or "{}")
except (OSError, ValueError, subprocess.SubprocessError):
    sys.exit(0)  # (a helper which does not list : the push says it)
sys.exit(0 if any(server in listed for server in servers) else 1)
PYTHON
}
if [ "$dry" = 0 ]; then
    if [ -n "${DOCKERHUB_TOKEN:-}" ]; then
        printf '%s' "$DOCKERHUB_TOKEN" | docker login --username "${DOCKERHUB_USERNAME:-$namespace}" --password-stdin docker.io >/dev/null \
            || fail "Docker Hub refused DOCKERHUB_TOKEN"
    elif ! logged_in; then
        fail "Not logged in to Docker Hub : docker login -u $namespace (the password : a personal access token, Read & Write)"
    fi
fi

# The builder of release.sh, with what the image is made of.
if ! docker buildx inspect "$builder" >/dev/null 2>&1; then
    echo "Making the builder $builder of buildx (docker-container)…"
    docker buildx create --name "$builder" --driver docker-container >/dev/null
fi
build=(docker buildx build --builder "$builder" --progress=plain --file "$here/docker/Dockerfile" --platform "$platforms"
    "${build_args[@]}" --cache-from "type=local,src=$here/docker/cache")

if [ "$dry" = 1 ]; then
    echo "──── the image, as it would be pushed (nothing is sent)"
    "${build[@]}" --provenance=false --sbom=false --metadata-file "$work/dry-run.json" \
        --output "type=image,name=docker.io/$repository:$version,push=false,rewrite-timestamp=true" "$here"
    digest="$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get("containerimage.digest", ""))' "$work/dry-run.json")"
    if [ "$digest" = "$built_digest" ]; then
        same="the image release.sh built, byte for byte"
    else
        same="release.sh built $built_digest : not the same bytes"
    fi
    [ "$published" = 0 ] || echo "ℹ️  $repository:$version is on Docker Hub already : only its other tags would be set"
    echo "✔ Dry run : $repository:$version is $digest ($same). Tags : ${tags//,/, }. Run it again without --dry-run to publish."
    exit 0
fi

if [ "$published" = 1 ]; then
    # Never pushed twice : the version is there, its other tags point at it.
    echo "✔ $repository:$version is on Docker Hub already"
    others=()
    for reference in "${references[@]}"; do [ "$reference" = "$repository:$version" ] || others+=(--tag "$reference"); done
    if [ ${#others[@]} -gt 0 ]; then
        docker buildx imagetools create "${others[@]}" "$repository:$version"
    fi
else
    tag_options=()
    for reference in "${references[@]}"; do tag_options+=(--tag "$reference"); done
    echo "──── pushing $repository:$version"
    # The image of each processor is the one release.sh built (its layers from docker/cache) ; the SBOM and the
    # provenance are made now, next to them in the index.
    "${build[@]}" "${tag_options[@]}" --sbom=true --provenance=mode=max \
        --annotation "index:org.opencontainers.image.description=API Maker : the open source Supabase alternative, written in Rust." \
        --metadata-file "$work/push.json" --output "type=image,push=true,rewrite-timestamp=true" "$here"
    echo "✔ pushed : $(python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get("containerimage.digest", ""))' "$work/push.json")"
fi

# What Docker Hub serves now.
docker buildx imagetools inspect "$repository:$version" | sed -n '1,14p'
if [ "$readme" = 1 ]; then
    [ -n "${DOCKERHUB_TOKEN:-}" ] || fail "--readme : DOCKERHUB_TOKEN (and DOCKERHUB_USERNAME) are needed for the API of Docker Hub"
    # shellcheck disable=SC2154 # (hub_status : set by hub_call of docker/hub.sh)
    hub_login "${DOCKERHUB_USERNAME:-$namespace}" "$DOCKERHUB_TOKEN" || fail "Docker Hub refused the token (HTTP $hub_status)"
    short="Open source Supabase alternative in Rust : self-hosted backend, plus REST APIs for your databases"
    full="$(cat "$here/docker/README.md")"
    hub_call PATCH "/v2/repositories/$namespace/$name/" \
        "{\"description\": $(hub_text "${short:0:100}"), \"full_description\": $(hub_text "$full")}"
    case "$hub_status" in
        200 | 201) echo "✔ the page of $repository on Docker Hub is docker/README.md" ;;
        *) fail "Docker Hub did not take the page of $repository (HTTP $hub_status) : $(hub_json 'data.get("message") or data.get("detail") or ""')" ;;
    esac
fi
# shellcheck disable=SC2034 # (hub_call reads it : the visibility is asked without a token)
hub_token=""
hub_call GET "/v2/repositories/$namespace/$name/"
if [ "$hub_status" != 200 ] || [ "$(hub_json 'data.get("is_private")')" = True ]; then
    echo "⚠️  $repository is not public : API Maker Launchpad and people pull it without logging in. Make it public : https://hub.docker.com/repository/docker/$repository/settings"
fi
echo "✔ API Maker $version is on Docker Hub : docker pull $repository:$version  (https://hub.docker.com/r/$repository)"
