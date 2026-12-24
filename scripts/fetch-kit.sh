#!/usr/bin/env bash
# Fetches the pinned model kit (assets/shade-workshop.pin.json, an immutable build of
# moritzbrantner/asset-tooling) into target/shade-workshop, with its archive as kit.tar for the page.
# Renovate moves the pin to a newer build.
set -euo pipefail
cd "$(dirname "$0")/.."

pin=assets/shade-workshop.pin.json
folder=target/shade-workshop
field() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$pin" "$1"; }
matches() { echo "$1  $2" | sha256sum --check --status; }

if [[ -f "$folder/kit.tar" ]] && matches "$(field tarSha256)" "$folder/kit.tar"; then
  exit 0
fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl --fail --location --silent --show-error --retry 3 --max-time 300 --max-filesize 33554432 \
  --output "$work/kit.tar" "$(field tarUrl)"
if ! matches "$(field tarSha256)" "$work/kit.tar"; then
  echo "$(field tarUrl) is not what $pin names" >&2
  exit 1
fi
mkdir "$work/kit"
tar -xf "$work/kit.tar" -C "$work/kit" --no-same-owner --no-same-permissions
mv "$work/kit.tar" "$work/kit/"
rm -rf "$folder"
mkdir -p target
mv "$work/kit" "$folder"
echo "the model kit is in $folder"
