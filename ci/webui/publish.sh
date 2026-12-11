#!/usr/bin/env bash
# Usage: publish.sh STAGING DESTINATION. Makes DESTINATION hold exactly the staged bundle,
# keeping any tracked .gitkeep. Unchanged files are left alone.
set -euo pipefail
staging="$(realpath -- "${1:?usage: publish.sh STAGING DESTINATION}")"
destination="$(realpath -- "${2:?usage: publish.sh STAGING DESTINATION}")"
[[ -f "$staging/index.html" ]] || { echo 'the staged bundle has no index.html' >&2; exit 1; }
[[ "$staging" == "$destination"/.webui.* ]] || { echo 'staging must be a .webui.* directory inside the destination' >&2; exit 1; }
# Old files the new bundle lacks go first, deepest first; other staging directories are not ours.
(cd "$destination" && find . -mindepth 1 -depth ! -path './.gitkeep' ! -path './.webui.*' -print0) |
    while IFS= read -r -d '' name; do
        if [[ -d "$destination/$name" && ! -L "$destination/$name" ]]; then
            [[ -d "$staging/$name" ]] || rmdir -- "$destination/$name"
        elif [[ ! -f "$staging/$name" ]]; then
            rm -f -- "$destination/$name"
        fi
    done
(cd "$staging" && find . -mindepth 1 -type d -print0) |
    while IFS= read -r -d '' name; do mkdir -p -- "$destination/$name"; done
# index.html goes last: until it lands, the old page still names files that exist.
(cd "$staging" && find . -type f ! -path './index.html' -print0) |
    while IFS= read -r -d '' name; do
        cmp -s -- "$staging/$name" "$destination/$name" || mv -f -- "$staging/$name" "$destination/$name"
    done
cmp -s -- "$staging/index.html" "$destination/index.html" || mv -f -- "$staging/index.html" "$destination/index.html"
