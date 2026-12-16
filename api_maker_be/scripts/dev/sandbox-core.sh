#!/usr/bin/env bash
# Builds the core of the sandboxes : API Maker itself as a library the runners load (the agent of a runner), for the
# machine of the containers : Linux of the architecture of this machine, against the glibc of Ubuntu 22.04 (2.35),
# which every image of the runtimes has or is newer than.
#
#   am_agent.node        an addon of Node-API (crate am-napi), the door of Node.js and Bun to the core
#   libam_agent.so       a library of functions of C (crate am-ffi), the core
#
#   scripts/dev/sandbox-core.sh          builds them, prints the folder they are in
#   scripts/dev/sandbox-core.sh path     prints where they are (or would be) without building
#
# The server finds them there by itself (target/sandbox/) and puts each into the images of the sandboxes of its
# runtimes : what code in a sandbox asks of `g.sys` (`g.sys.db.getAll`) is then answered inside that sandbox, which
# reads the databases itself. Without them the server says so in its log, and answers those calls itself.
#
# Build them again whenever a source of the workspace changed : a core built from other sources than the server is
# left out (the server says so when it starts), so that the two never answer as two versions of API Maker. A server run
# from its sources (target/<profile>/api_maker_be) runs this script itself before it serves, when the core is not of
# its sources (crates/api-maker-be/src/sources.rs).
#
# They are compiled inside Docker, in the image the releases are built in (scripts/release/Dockerfile.builder), with
# volumes of its own for what was compiled and for the packages of crates.io : a second build is quick.
#
# That image has the stable Rust of this machine (the one release.sh builds with), not the nightly of
# rust-toolchain.toml, and Cargo.toml asks for what only nightly knows : the cargo-features line, the cranelift code
# generator of the profiles dev and fast (with no optimisation in fast), the -Z flags of .cargo/config.toml.
# release.sh builds from a copy of the sources which drops those lines. Not this script : Cargo.toml is one of the
# sources a build is named after (crates/am-build), and the cores of a patched copy would match no server built from
# this working tree. The working tree is compiled as it is, and the stable compiler is told to accept the nightly
# parts (RUSTC_BOOTSTRAP=1, which the Linux kernel builds with too). The profile compiles with LLVM at opt-level 3
# (CARGO_PROFILE_<profile>_CODEGEN_BACKEND and _OPT_LEVEL : the environment, which names no build), whatever
# Cargo.toml says : an agent compiled without optimisation answers `g.sys` with nearly twice the processor time.
#
# The server these cores match is one built from this working tree as it is now, with any toolchain and any profile
# (`cargo run` with the nightly of rust-toolchain.toml included) : the name of a build hashes the sources, not how
# they were compiled. A release, or a server built from a copy release.sh patched, has another Cargo.toml : it leaves
# these cores out, unless it runs with AM_SANDBOX_CORE_ANY=1 (for who knows that the rest of the sources match).
#
# The working tree is seen in the container at its own path, not at one path for all : cargo, which compares the
# times of files, would take what it compiled from another working tree (a git worktree, a copy) in the same volume
# for the build of this one, and the cores would carry the name of the other's sources.
#   AMRS_CORE_OUT       the folder they are put into (target/sandbox : the one a server of this working tree looks in)
#   AMRS_CORE_PROFILE   the profile they are built with (fast : optimised, without the minutes of fat LTO)
#   AMRS_CORE_MEMORY    the memory of the container which compiles (8g)
#   AMRS_CORE_JOBS      how many crates are compiled at a time (6)
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
case "$(uname -m)" in
    arm64 | aarch64) triple=aarch64-unknown-linux-gnu; arch=arm64 ;;
    *) triple=x86_64-unknown-linux-gnu; arch=x64 ;;
esac
out="${AMRS_CORE_OUT:-$root/target/sandbox}"
if [ "${1:-build}" = "path" ]; then
    echo "$out"
    exit 0
fi
export PATH="$HOME/.cargo/bin:$PATH"
profile="${AMRS_CORE_PROFILE:-fast}"
# The stable Rust release.sh builds with (rust-toolchain.toml of its copy), and the builder named the way
# scripts/release/build.sh names it : the two share it. A version of nightly or beta is no name rustup installs.
rust_version="$(RUSTUP_TOOLCHAIN=stable rustc --version 2>/dev/null | awk '{print $2}' || true)"
case "$rust_version" in "" | *-*) rust_version=stable ;; esac
image="am-release-builder:$rust_version-$(shasum -a 256 "$root/scripts/release/Dockerfile.builder" | cut -c1-12)"
if ! docker image inspect "$image" >/dev/null 2>&1; then
    echo "making the builder $image" >&2
    docker build -t "$image" --build-arg "RUST_VERSION=$rust_version" -f "$root/scripts/release/Dockerfile.builder" "$root/scripts/release" >&2
fi
# The volume of what was compiled is this working tree's own : cargo names what it compiled of a crate of the
# workspace after its path in the workspace (crates/am-ssr), not after the folder of the working tree. Two working trees
# of the same crates (two repositories, a git worktree, a copy) in one volume would take each other's builds : the
# output of a build script which names the files of the other tree, a crate compiled from the other's sources.
volume="am-dev-target-$arch-$(printf '%s' "$root" | shasum -a 256 | cut -c1-12)"
profile_variable="CARGO_PROFILE_$(echo "$profile" | tr 'a-z-' 'A-Z_')"
mkdir -p "$out"
# Docker of a Mac can show nothing at a path below /Volumes in a container (OrbStack 2.0.1) : the tree is then below /src,
# at a path of its own all the same.
seen_at="$root"
docker run --rm -v "$root:$root:ro" "$image" test -f "$root/Cargo.toml" || seen_at="/src$root"
# Capped : the other containers of the machine (the databases of a developer) keep their memory.
# The rustflags of .cargo/config.toml are the nightly's of this machine : a flag a newer nightly brought
# (`-Cunsafe-allow-abi-mismatch=target-feature`, for cranelift) is one the stable compiler of the image does not know,
# RUSTC_BOOTSTRAP or not. The build here is LLVM's and needs none of them but the threads of the front end : an
# CARGO_ENCODED_RUSTFLAGS of the environment wins over every build.rustflags (as in scripts/release/build_macos.sh).
docker run --rm --memory="${AMRS_CORE_MEMORY:-8g}" -e "CARGO_BUILD_JOBS=${AMRS_CORE_JOBS:-6}" \
    -e "CARGO_ENCODED_RUSTFLAGS=-Zthreads=8" \
    -v "$root:$seen_at:ro" -w "$seen_at" \
    -v am-release-registry:/usr/local/cargo/registry \
    -v "$volume:/target" \
    -e CARGO_TARGET_DIR=/target \
    -e RUSTC_BOOTSTRAP=1 -e "${profile_variable}_CODEGEN_BACKEND=llvm" -e "${profile_variable}_OPT_LEVEL=3" \
    "$image" cargo build --locked --profile "$profile" --target "$triple" -p am-napi -p am-ffi >&2
# Out of the volume, under another name first : a server which reads a file never meets half of it. The name is this
# run's (its process) : two builds at once (a server started again while the build it started went on) do not write
# the same file.
docker run --rm -v "$volume:/target:ro" -v "$out:/out" "$image" sh -c "
    set -e
    for pair in libam_napi.so:am_agent.node libam_ffi.so:libam_agent.so; do
        built=\${pair%%:*}
        named=\${pair##*:}
        cp /target/$triple/$profile/\$built /out/\$named.new.$$
        newest=\$(objdump -T /out/\$named.new.$$ | grep -o 'GLIBC_[0-9.]*' | sort -t. -k2,2n -k3,3n | tail -1)
        echo \"\$named : newest glibc asked for : \$newest\" >&2
        # A library is loaded by a runner while it runs : nothing of it may ask for a place in the storage of the
        # threads of the program (the runner then says \"cannot allocate memory in static TLS block\", and works
        # without it).
        if readelf -rW /out/\$named.new.$$ | grep -q 'TLS_TPREL\\|TLS_TPOFF'; then
            echo \"\$named keeps storage of threads the way a program does : a runner can not load it\" >&2
            rm -f /out/*.new.$$
            exit 1
        fi
    done
" >&2
for named in am_agent.node libam_agent.so; do
    mv "$out/$named.new.$$" "$out/$named"
done
echo "$out"
