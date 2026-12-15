#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

rustup target add aarch64-apple-ios
cargo build --release --target aarch64-apple-ios

SDK=$(xcrun --sdk iphoneos --show-sdk-path)
CC=$(xcrun --sdk iphoneos --find clang)

OUT="target/ipa"
APP="$OUT/Payload/YaMusicRS.app"
rm -rf "$OUT"
mkdir -p "$APP"

cp apple/Info.plist "$APP/Info.plist"
cp ../packaging/icons/512.png "$APP/AppIcon.png" 2>/dev/null || cp ../packaging/icons/256.png "$APP/AppIcon.png"
printf 'APPL????' > "$APP/PkgInfo"

"$CC" \
  -arch arm64 \
  -isysroot "$SDK" \
  -miphoneos-version-min=14.0 \
  -fobjc-arc \
  apple/main.m \
  apple/IosBridge.m \
  target/aarch64-apple-ios/release/libyamusic_ios.a \
  -o "$APP/YaMusicRS" \
  -framework UIKit \
  -framework Foundation \
  -framework AVFoundation \
  -framework MediaPlayer \
  -framework AudioToolbox \
  -framework CoreAudio \
  -framework CoreGraphics \
  -framework QuartzCore \
  -framework Metal \
  -framework OpenGLES \
  -framework Security \
  -framework SystemConfiguration \
  -framework CFNetwork \
  -framework CoreText \
  -framework CoreFoundation \
  -framework ImageIO \
  -lc++ \
  -ObjC

cd "$OUT"
zip -qr ../yamusic-rs-ios.ipa Payload
cd ..
echo "Built: ios/target/yamusic-rs-ios.ipa"
