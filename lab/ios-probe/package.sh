#!/bin/sh
# Laboratory tipa packager. The signer is the pinned vphone host-ldid resolver.
# It does not search PATH and it does not call a Nix ldid.
set -eu
here=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
dir=$here
resolver=
for _ in 1 2 3 4 5 6 7 8; do
  if [ -x "$dir/wwn-vphone/scripts/host-ldid.sh" ]; then
    resolver=$dir/wwn-vphone/scripts/host-ldid.sh
    break
  fi
  parent=$(dirname "$dir")
  if [ "$parent" = "$dir" ]; then
    break
  fi
  dir=$parent
done
if [ -z "$resolver" ]; then
  echo "host-ldid.sh not found from $here" >&2
  exit 1
fi
signer=$("$resolver")
case "${1:-}" in
  signer)
    printf '%s\n' "$signer"
    "$signer" 2>&1 | head -1
    exit 0
    ;;
esac
echo "link not admitted by this invocation (signer check only): $signer" >&2
exit 75
