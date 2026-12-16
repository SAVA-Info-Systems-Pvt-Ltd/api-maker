#!/usr/bin/env bash
# Writes again the declarations of Node.js the code editors get from a server whose folder has no packages
# (crates/am-core/assets/standalone/editor-types.json.br, see crates/am-core/src/standalone.rs) from the package
# @types/node : the one of tools/node_modules (`npm install` in tools/ first, its version is the one of
# tools/package.json), or the folder given.
#
#   tools/js/copy_editor_types.sh [<folder of the package : .../node_modules/@types/node>]
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
folder="$(cd "${1:-$here/tools/node_modules/@types/node}" && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
cd "$here"
AM_TYPES_NODE="$folder" cargo test -p am-core --lib standalone::tests::write_the_editor_types -- --ignored --exact >/dev/null
# The declarations are built into the program : the tests check them as built.
cargo test -p am-core --lib standalone:: >/dev/null
ls -l crates/am-core/assets/standalone/editor-types.json.br
echo "copied from $folder"
