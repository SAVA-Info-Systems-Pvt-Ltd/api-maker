#!/usr/bin/env bash
# ======================================================================================================================
#  The Docker image of a release of API Maker v4, made from its publish folder (release.sh runs it once the folder is
#  written ; run it again by hand for a folder whose image did not build) :
#
#      bash scripts/release/docker/image.sh --out=../____publish_rust
#
#  1. writes what Docker Hub publishing needs into the folder : docker/ (Dockerfile, docker-entrypoint.sh, the sample
#     docker-compose.yml, README.md : the page of the image on Docker Hub) and publish-to-docker.sh ;
#  2. builds the image for the processors of the Linux archives of tar/ (linux/amd64 and linux/arm64 for a release),
#     with the builder api-maker-release of buildx (docker-container : one image for both processors ; the amd64 one
#     runs its few steps under the amd64 emulation of Docker, as the profiles of release.sh do), nothing pushed. What it
#     is made of goes into docker/cache : publish-to-docker.sh pushes the same image from it, byte for byte, without the
#     steps running again ;
#  3. loads the image of this machine's processor into Docker as savainfosystems/api-maker:<version> and checks that
#     its program answers its version : API Maker Launchpad, Docker Compose or `docker run` of this machine use it
#     before it is published (nothing is pulled while Docker has it). The one which had this name before goes ;
#  4. writes docker/image.json : the repository, the version, the processors, the digest, what it was built with.
#
#  Options : --out=<publish folder> (required), --repository=<namespace>/<name> (AM_DOCKER_REPOSITORY, else
#  savainfosystems/api-maker), --revision=<commit of the sources> (an OCI label), --no-load (no step 3).
#  Needs Docker with buildx, Python 3.
# ======================================================================================================================
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
out=""
repository="${AM_DOCKER_REPOSITORY:-savainfosystems/api-maker}"
revision=""
load=1
builder="${AM_DOCKER_BUILDER:-api-maker-release}"
for argument in "$@"; do
    case "$argument" in
        --out=*) out="${argument#*=}" ;;
        --repository=*) repository="${argument#*=}" ;;
        --revision=*) revision="${argument#*=}" ;;
        --no-load) load=0 ;;
        -h | --help) sed -n '2,/^# ====/p' "$0" | sed '$d'; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
fail() { printf '✖  %s\n' "$*" >&2; exit 1; }
[ -n "$out" ] || fail "--out=<the publish folder of the release> is required"
[ -f "$out/manifest.json" ] || fail "$out has no manifest.json : it is no publish folder of release.sh"
out="$(cd "$out" && pwd)"
case "$repository" in */*) ;; *) fail "--repository : <namespace>/<name>, not $repository" ;; esac
command -v python3 >/dev/null || fail "Python 3 is needed"

# The release : its number and when it was built (the time of the image : the same release builds the same image).
read -r version built <<<"$(python3 -c '
import json, sys
m = json.load(open(sys.argv[1]))
print(m["version"], m["built"])' "$out/manifest.json")"
[ -n "$version" ] || fail "no version in $out/manifest.json"
epoch="$(python3 -c '
import datetime, sys
print(int(datetime.datetime.strptime(sys.argv[1], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc).timestamp()))' "$built")"

# ---- 1. What publishing needs, in the folder
mkdir -p "$out/docker"
cp "$here/Dockerfile" "$here/docker-entrypoint.sh" "$here/docker-compose.yml" "$here/README.md" "$here/hub.sh" "$out/docker/"
chmod 755 "$out/docker/docker-entrypoint.sh"
# The build context is the publish folder : the image needs the archives of Linux and its entrypoint, nothing else.
printf '*\n!tar/api-maker-*-linux-*.tar.gz\n!docker/docker-entrypoint.sh\n' >"$out/docker/Dockerfile.dockerignore"
cp "$here/publish-to-docker.sh" "$out/publish-to-docker.sh"
chmod 755 "$out/publish-to-docker.sh"
echo "✔ docker/ and publish-to-docker.sh are in $out"

# ---- 2. The image, for the processors of the archives
platforms=""
for arch in x64 arm64; do
    [ -f "$out/tar/api-maker-$version-linux-$arch.tar.gz" ] || continue
    case "$arch" in x64) platform=linux/amd64 ;; arm64) platform=linux/arm64 ;; esac
    platforms="${platforms:+$platforms,}$platform"
done
[ -n "$platforms" ] || fail "$out/tar has no Linux archive of $version : the image is made of them"
command -v docker >/dev/null && docker info >/dev/null 2>&1 || fail "Docker does not answer : start it"
docker buildx version >/dev/null 2>&1 || fail "docker buildx is needed (Docker Desktop, OrbStack and docker-ce have it)"

# The builder : a BuildKit of its own (the image store of Docker keeps one processor per image ; this one builds the
# image of both). Made once, kept : what it built stays in it for the next release.
if ! docker buildx inspect "$builder" >/dev/null 2>&1; then
    echo "Making the builder $builder of buildx (docker-container)…"
    docker buildx create --name "$builder" --driver docker-container >/dev/null
fi
supported="$(docker buildx inspect "$builder" --bootstrap 2>/dev/null | sed -n 's/^Platforms: *//p' | head -n 1)"
for platform in ${platforms//,/ }; do
    case ", $supported," in
        *", $platform,"* | *", $platform*,"*) ;;
        *) fail "the builder $builder can not build $platform (it builds $supported) : Docker needs the emulation of that processor.
   OrbStack : orb stop && orb start (it registers Rosetta again). Docker Engine : docker run --privileged --rm tonistiigi/binfmt --install all" ;;
    esac
done

build_args=(
    --build-arg "VERSION=$version"
    --build-arg "CREATED=$built"
    --build-arg "REVISION=$revision"
    --build-arg "REPOSITORY=$repository"
    --build-arg "SOURCE_DATE_EPOCH=$epoch"
)
image="docker.io/$repository:$version"
# The image of this machine's processor goes into Docker too (step 3) : built beside the one of both, whose steps it shares
# in the builder, so that it takes no time of its own.
native=""
case "$(docker info --format '{{.Architecture}}' 2>/dev/null)" in
    x86_64 | amd64) native=linux/amd64 ;;
    aarch64 | arm64) native=linux/arm64 ;;
esac
loading=""
before=""
trap '[ -z "$loading" ] || kill "$loading" 2>/dev/null || true' EXIT
if [ "$load" = 1 ] && [ -n "$native" ] && [[ ",$platforms," == *",$native,"* ]]; then
    before="$(docker image inspect "$repository:$version" --format '{{.Id}}' 2>/dev/null || true)"
    docker buildx build --builder "$builder" --progress=quiet --provenance=false --sbom=false \
        --file "$out/docker/Dockerfile" --platform "$native" "${build_args[@]}" \
        --output "type=docker,name=$repository:$version,rewrite-timestamp=true" \
        "$out" >/dev/null &
    loading=$!
fi
# (braces : bash of macOS, in a UTF-8 locale, reads the first byte of … as a letter of the name)
echo "Building $repository:$version for ${platforms}…"
rm -rf "$out/docker/cache.new"
started=$SECONDS
# (no attestation here : publish-to-docker.sh adds the SBOM and the provenance when it pushes ; without them the
# digest says the bytes of the image alone, which a dry run of publish-to-docker.sh compares)
docker buildx build --builder "$builder" --progress=plain --provenance=false --sbom=false \
    --file "$out/docker/Dockerfile" --platform "$platforms" "${build_args[@]}" \
    --cache-to "type=local,dest=$out/docker/cache.new" \
    --output "type=image,name=$image,push=false,rewrite-timestamp=true" \
    --metadata-file "$out/docker/build.json" \
    "$out"
rm -rf "$out/docker/cache"
mv "$out/docker/cache.new" "$out/docker/cache"
digest="$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1])).get("containerimage.digest", ""))' "$out/docker/build.json")"
rm -f "$out/docker/build.json"
echo "✔ $repository:$version ($platforms) : $digest, $((SECONDS - started)) s"

# ---- 3. The image of this processor in Docker, and its program answering
loaded=""
if [ -n "$loading" ]; then
    wait "$loading" || fail "the image of $native did not go into Docker (see above)"
    loading=""
    said="$(docker run --rm "$repository:$version" --version 2>&1 | head -n 1)"
    case "$said" in
        *"$version"*) echo "✔ $repository:$version ($native) is in Docker : $said" ;;
        *) fail "the image of $native does not run API Maker $version : $said" ;;
    esac
    loaded="$repository:$version"
    # The image which had this name before, of an earlier build of the same version, has none now : it goes, unless a
    # container still uses it (docker refuses then).
    if [ -n "$before" ] && [ "$(docker image inspect "$before" --format '{{len .RepoTags}}' 2>/dev/null)" = 0 ]; then
        docker rmi "$before" >/dev/null 2>&1 || true
    fi
fi

# ---- 4. What was built
python3 - "$out/docker/image.json" "$repository" "$version" "$platforms" "$digest" "$built" "$revision" "$epoch" "$loaded" <<'PYTHON'
import json, sys
path, repository, version, platforms, digest, built, revision, epoch, loaded = sys.argv[1:]
json.dump({
    "repository": repository,
    "version": version,
    "platforms": platforms.split(","),
    "digest": digest,
    "built": built,
    "buildArgs": {"VERSION": version, "CREATED": built, "REVISION": revision, "REPOSITORY": repository,
                  "SOURCE_DATE_EPOCH": epoch},
    "loaded": loaded,
}, open(path, "w"), indent=4)
open(path, "a").write("\n")
PYTHON
echo "✔ docker/image.json : publish it with ./publish-to-docker.sh"
