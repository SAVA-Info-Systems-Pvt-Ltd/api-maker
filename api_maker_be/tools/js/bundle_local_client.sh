#!/usr/bin/env bash
# Writes again the bundle of the local client the server carries (crates/am-core/assets/standalone/localClient.js,
# see crates/am-core/src/standalone.rs) from its source : local-client/local-client.ts of this repository with what
# it imports. Run it after the source changes (a test fails while the bundle is not the source bundled).
#
#   tools/js/bundle_local_client.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
cd "$here"
cargo test -p am-core --lib standalone::tests::write_the_local_client -- --ignored --exact >/dev/null
# The bundle is built into the program : the tests check it as built.
cargo test -p am-core --lib standalone:: >/dev/null
ls -l crates/am-core/assets/standalone/localClient.js
echo "bundled from $here/local-client"
