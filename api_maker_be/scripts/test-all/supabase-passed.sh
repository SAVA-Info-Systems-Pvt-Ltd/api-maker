#!/usr/bin/env bash
# Did the comparison with Supabase pass for the sources as they are now ? `run.sh supabase` notes it, `release.sh` asks it before it
# changes anything : a release which answers another way than Supabase does stops there.
#
#   scripts/test-all/supabase-passed.sh sources          names the sources as they are now
#   scripts/test-all/supabase-passed.sh note <sources>   the comparison passed for the sources of this name. It is not noted when they
#                                                        changed meanwhile : what was asked was not what is there.
#   scripts/test-all/supabase-passed.sh check            ends with 0 when it passed for the sources as they are now
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
be="$(cd "$here/../.." && pwd)"
file="${AM_TEST_ALL_FOLDER:-$be/target/test-all}/supabase.passed"

# What decides how the engine answers, and what it is asked : every file, committed or not.
sources() {
    cd "$be" && git ls-files -z --cached --others --exclude-standard -- \
        crates tools/supabase_compat tools/supabase_to_api_maker_project Cargo.lock \
        | sort -z | while IFS= read -r -d '' path; do [ -f "$path" ] && printf '%s\0' "$path"; done \
        | xargs -0 shasum -a 256 | shasum -a 256 | cut -d' ' -f1
}

case "${1:-check}" in
    sources) sources ;;
    note)
        now="$(sources)"
        if [ "${2:-}" != "$now" ]; then
            echo "The sources changed while they were compared with Supabase : run it again" >&2
            exit 1
        fi
        mkdir -p "$(dirname "$file")"
        printf '%s\t%s\n' "$now" "$(date '+%F %H:%M')" >"$file"
        ;;
    check)
        [ -f "$file" ] && [ "$(cut -f1 "$file")" = "$(sources)" ] && exit 0
        if [ -f "$file" ]; then
            echo "The sources changed since the comparison with Supabase passed ($(cut -f2 "$file")) :"
        else
            echo "The comparison with Supabase never passed for these sources :"
        fi
        echo "  scripts/test-all/run.sh supabase"
        exit 1
        ;;
    *)
        echo "supabase-passed.sh sources | note <sources> | check" >&2
        exit 2
        ;;
esac
