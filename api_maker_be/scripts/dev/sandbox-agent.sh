#!/usr/bin/env bash
# Builds the agent which runs inside the sandboxes (crate am-agent, binary am_agent) for the machine of the
# containers : Linux of the architecture of this machine, linked statically, so it runs in any image.
#
#   scripts/dev/sandbox-agent.sh         builds it, prints its path
#   scripts/dev/sandbox-agent.sh path    prints where it is (or would be) without building
#
# Not needed to run API Maker : without it the backend builds the agent itself, with the rustc of this machine when
# it has the target, else inside Docker (am_sandbox::agent::Supply). Pass the path as AM_SANDBOX_AGENT to use it.
#
# Needs the target once : rustup target add aarch64-unknown-linux-musl (or x86_64-unknown-linux-musl). It is compiled
# with the toolchain of rust-toolchain.toml (nightly), and a target belongs to one toolchain : run that command in this
# repository, where rustup picks that one (a target added for stable does not count). The script names the command when that target is missing.
# The launcher carries no name of a build (crate am-agent depends on none) : any toolchain makes one the server takes.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
case "$(uname -m)" in
    arm64 | aarch64) target=aarch64-unknown-linux-musl ;;
    *) target=x86_64-unknown-linux-musl ;;
esac
binary="$root/target/$target/release/am_agent"
if [ "${1:-build}" = "path" ]; then
    echo "$binary"
    exit 0
fi
export PATH="$HOME/.cargo/bin:$PATH"
if command -v rustup >/dev/null; then
    toolchain="$(cd "$root" && rustup show active-toolchain 2>/dev/null | awk 'NR == 1 {print $1}' || true)"
    if [ -n "$toolchain" ] && ! rustup target list --installed --toolchain "$toolchain" 2>/dev/null | grep -x "$target" >/dev/null; then
        echo "the toolchain of this repository ($toolchain) has no target $target : rustup target add --toolchain $toolchain $target" >&2
        exit 1
    fi
fi
linker_var="CARGO_TARGET_$(echo "$target" | tr 'a-z-' 'A-Z_')_LINKER"
export "$linker_var"=rust-lld
(cd "$root" && cargo build --release -p am-agent --bin am_agent --target "$target" >&2)
echo "$binary"
