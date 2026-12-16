# What the releases keep from one build to the next, in one folder on the disk of this machine, not in Docker : a
# removal of the containers, volumes or images of Docker loses none of it. Sourced by release.sh, build.sh, pgo.sh and
# build_macos.sh once `root` is set. The folder (AM_RELEASE_CACHE, default ../____release_cache next to this repository :
# API_Maker_Full/____release_cache) holds :
#
#   linux-x64/, linux-arm64/   the cargo target folders of Linux (compile_linux.sh mounts them at /target/<arch>), the
#                              profiles of the runs of each (<rust>/pgo, scripts/release/pgo.sh) with them
#   win32-x64/                 the cargo target folder of Windows (/target/win32-x64)
#   cargo-registry/            the packages of crates.io the builder downloaded (/usr/local/cargo/registry)
#   darwin/                    the cargo target folders of macOS (build_macos.sh)
#   images/                    the builder of the releases (docker save) : loaded again when Docker lost it, instead of
#                              made again
#
# release.sh exports AM_RELEASE_CACHE : build.sh and pgo.sh then run from the copy of the sources, whose `..` is not
# next to this repository.

release_cache="${AM_RELEASE_CACHE:-$(cd "$root/.." && pwd)/____release_cache}"
mkdir -p "$release_cache"
release_cache="$(cd "$release_cache" && pwd)"
export AM_RELEASE_CACHE="$release_cache"

# cache_folder <name> [<Docker volume> <image>] : the folder <name> of the cache, made when it is not there. The first
# time, what the scripts before kept in that Docker volume is copied into it (through a container of <image>), so that
# nothing is compiled again for the move ; the volume itself stays (`docker volume rm <volume>` once it is not needed).
# A copy which stopped halfway is made again : the folder is ready once .ready is there.
cache_folder() {
    local folder="$release_cache/$1" volume="${2:-}" image="${3:-}"
    if [ ! -e "$folder/.ready" ]; then
        mkdir -p "$folder"
        if [ -n "$volume" ] && [ -n "$image" ] && docker volume inspect "$volume" >/dev/null 2>&1; then
            echo "copying the Docker volume $volume into $folder (once : the release cache is kept there now)" >&2
            docker run --rm -v "$volume:/from:ro" -v "$folder:/to" "$image" sh -c 'cp -a /from/. /to/' >&2 \
                || { echo "the volume $volume was not copied into $folder" >&2; return 1; }
        fi
        touch "$folder/.ready"
    fi
    printf '%s\n' "$folder"
}

# builder_image <image> <rust version> <folder of Dockerfile.builder> : the builder of the releases, there when this returns. Loaded
# from images/ of the cache when Docker does not have it, else made (and saved there). Saved there too when Docker has
# it and the cache does not ; the saved builders of another Rust or of another Dockerfile.builder go.
builder_image() {
    local image=$1 rust_version=$2 context=$3 images="$release_cache/images" saved file
    saved="$images/$(printf '%s' "$image" | tr ':/' '__').tar"
    if ! docker image inspect "$image" >/dev/null 2>&1; then
        if [ -f "$saved" ] && docker load -i "$saved" >/dev/null && docker image inspect "$image" >/dev/null 2>&1; then
            echo "the builder $image : loaded from $saved"
        else
            echo "making the builder $image"
            docker build -t "$image" --build-arg "RUST_VERSION=$rust_version" -f "$context/Dockerfile.builder" "$context" \
                || return 1
        fi
    fi
    if [ ! -f "$saved" ]; then
        mkdir -p "$images"
        echo "saving the builder $image into $saved"
        docker save -o "$saved.tmp" "$image" && mv -f "$saved.tmp" "$saved" || { rm -f "$saved.tmp"; return 1; }
    fi
    for file in "$images"/*.tar "$images"/*.tar.tmp; do
        [ -e "$file" ] && [ "$file" != "$saved" ] && rm -f "$file"
    done
    return 0
}
