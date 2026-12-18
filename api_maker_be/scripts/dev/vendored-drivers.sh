#!/usr/bin/env bash
# The drivers kept in vendor/ (see vendor/README.md) are copies of published crates with changes of our own. Nothing
# brings a fix of their authors into such a copy by itself, so two things are kept and checked here :
#
#   - what exactly was changed : vendor/patches/<crate>.patch, the difference between the crate as it was published
#     and the copy (the files which were left out are named at its head) ;
#   - whether a newer version was released since.
#
#   scripts/dev/vendored-drivers.sh          checks both : 1 when a patch file is not the difference there is,
#                                            2 when a crate has a newer version than its copy
#   scripts/dev/vendored-drivers.sh write    writes the patch files anew, after a copy was changed on purpose
#
# Run it on a schedule (once a week does) and after every change of vendor/. It asks crates.io for the published
# sources and the newest versions : it needs the network, curl, tar, diff and cargo.
set -euo pipefail
cd "$(dirname "$0")/../.."

mode="${1:-check}"
crates=(mongodb mysql_async)
work="$(mktemp -d "${TMPDIR:-/tmp}/am-vendored-XXXXXX")"
trap 'rm -rf "$work"' EXIT
stale=0
behind=0

# The difference between a crate as published and its copy : one text, the same whoever makes it and whenever.
difference_of() {
    local name="$1" version="$2" published="$work/$1-$2"
    # Cargo.lock of a crate is left out : the .gitignore of the crate keeps it out of a clone, and the workspace's
    # own Cargo.lock is the one a build reads.
    local skip=(-x Cargo.lock)
    {
        echo "# $name $version : what vendor/$name changes of the crate as it was published."
        echo "# Made by scripts/dev/vendored-drivers.sh write ; applied to the published sources with"
        echo "#   patch -p1 -d $name-$version < vendor/patches/$name.patch"
        echo "#"
        echo "# Left out of the copy :"
        (diff -rq "${skip[@]}" "$published" "vendor/$name" || true) | sed -n "s|^Only in $published\(.*\): \(.*\)$|#   \1/\2|p" | sed 's|^#   /|#   |' | LC_ALL=C sort
        echo "# Added to the copy :"
        (diff -rq "${skip[@]}" "$published" "vendor/$name" || true) | sed -n "s|^Only in vendor/$name\(.*\): \(.*\)$|#   \1/\2|p" | sed 's|^#   /|#   |' | LC_ALL=C sort
        echo
        # The files which are in both, each with a head which names it once, without the day it was read.
        (diff -ru "${skip[@]}" "$published" "vendor/$name" || true) \
            | grep -v '^Only in ' \
            | sed -E "s|^diff -ru (-x [^ ]+ )*$published/(.*) vendor/$name/(.*)$|diff -ru a/\2 b/\3|" \
            | sed -E "s|^--- $published/([^	]*)	.*$|--- a/\1|" \
            | sed -E "s|^\+\+\+ vendor/$name/([^	]*)	.*$|+++ b/\1|"
    }
}

for name in "${crates[@]}"; do
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "vendor/$name/Cargo.toml" | head -1)"
    if [ -z "$version" ]; then
        echo "vendor/$name/Cargo.toml names no version" >&2
        exit 1
    fi
    curl -fsSL -o "$work/$name.crate" "https://static.crates.io/crates/$name/$name-$version.crate"
    tar -xzf "$work/$name.crate" -C "$work"
    difference_of "$name" "$version" > "$work/$name.patch"
    if [ "$mode" = "write" ]; then
        mkdir -p vendor/patches
        cp "$work/$name.patch" "vendor/patches/$name.patch"
        echo "$name $version : vendor/patches/$name.patch written"
    elif ! cmp -s "$work/$name.patch" "vendor/patches/$name.patch"; then
        echo "$name $version : vendor/patches/$name.patch is not the difference between the published crate and vendor/$name." >&2
        echo "    A change of the copy made on purpose : scripts/dev/vendored-drivers.sh write, and say why in vendor/README.md." >&2
        stale=1
    else
        echo "$name $version : the copy is the published crate with vendor/patches/$name.patch"
    fi
    # The newest version which was released, as cargo finds it.
    newest="$(cargo search "$name" --limit 1 2>/dev/null | sed -n "s/^$name = \"\([^\"]*\)\".*/\1/p" | head -1)"
    if [ -z "$newest" ]; then
        echo "    the newest version of $name could not be asked for" >&2
    elif [ "$newest" != "$version" ]; then
        echo "    $name $newest was released : the copy is $version. Read what changed (a fix of a flaw above all), copy the" >&2
        echo "    new version to vendor/$name, apply vendor/patches/$name.patch to it, and write the patch file anew." >&2
        behind=1
    fi
done

if [ "$stale" = 1 ]; then
    exit 1
fi
if [ "$behind" = 1 ]; then
    exit 2
fi
