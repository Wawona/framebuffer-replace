#!/bin/sh
# Laboratory tipa packager. Signer is the pinned vphone host-ldid resolver.
# It does not search PATH and it does not call a Nix ldid.
set -eu
here=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
repo=$(CDPATH= cd -- "$here/../.." && pwd)
dir=$repo
resolver=
for _ in 1 2 3 4 5 6; do
  if [ -x "$dir/../wwn-vphone/scripts/host-ldid.sh" ]; then
    resolver=$dir/../wwn-vphone/scripts/host-ldid.sh
    break
  fi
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
    shasum -a 256 "$signer"
    exit 0
    ;;
esac

rev=$(git -C "$repo" rev-parse HEAD)
sdk=$(xcrun --sdk iphoneos --show-sdk-path)
export SDKROOT=$sdk
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
export IPHONEOS_DEPLOYMENT_TARGET=15.0
(
  cd "$repo"
  cargo build -p fb-backend-ios --target aarch64-apple-ios --release
)
lib=$repo/target/aarch64-apple-ios/release/libfb_backend_ios.a
stage=$(mktemp -d)
app=$stage/Payload/FramebufferProbe.app
mkdir -p "$app"
cp "$here/Info.plist" "$app/Info.plist"
plutil -replace CFBundleVersion -string 4 "$app/Info.plist"
swiftc -sdk "$sdk" -target arm64-apple-ios15.0 -O \
  -module-name FramebufferProbe \
  "$here/main.swift" \
  "$lib" \
  -framework UIKit -framework Foundation -framework IOSurface -framework CoreFoundation \
  -o "$app/FramebufferProbe"
"$signer" -S"$here/entitlements.plist" "$app/FramebufferProbe"
out_dir=${FB_TIP_OUT:-$HOME/.vphone/artifacts/framebuffer-004f}
mkdir -p "$out_dir"
short=$(printf '%s' "$rev" | cut -c1-7)
tipa=$out_dir/FramebufferProbe-${short}-build4.tipa
rm -f "$tipa"
( cd "$stage" && zip -qr "$tipa" Payload )
printf 'source %s\n' "$rev"
printf 'sdk %s\n' "$sdk"
printf 'signer %s\n' "$signer"
shasum -a 256 "$signer" "$tipa"
lipo -info "$app/FramebufferProbe"
wc -c "$tipa"
rm -rf "$stage"
