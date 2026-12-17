#!/usr/bin/env bash
# Writes again the module `types` the runner of JavaScript gives code for `require('types')`
# (crates/am-sandbox/assets/javascript/types.js) : the declarations of API Maker
# (crates/am-core/assets/standalone/am-types/types.ts) compiled. Run it after types.ts changes : `cargo test` fails
# until then.
#
#   tools/js/compile_types.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
cd "$here"
cargo test -p am-core --lib standalone::tests::write_the_types -- --ignored --exact >/dev/null
# The client of JavaScript gives the app the same declarations and enums (clients/js/src/types.d.ts, types.js), and the
# calls of g.sys of the runner (calls.js) : written again from them (clients/g_library.py).
python3 clients/g_library.py >/dev/null
# The declarations are built into the program : the tests check them as built.
cargo test -p am-core --lib standalone:: >/dev/null
cargo test -p am-sandbox --lib javascript:: >/dev/null
ls -l crates/am-core/assets/standalone/am-types/types.ts crates/am-sandbox/assets/javascript/types.js
