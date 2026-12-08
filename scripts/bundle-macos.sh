#!/bin/sh
# Builds superfastcsv.app for macOS.
#
# Usage: scripts/bundle-macos.sh [target]   (default: aarch64-apple-darwin)
# Output: target/<target>/release/superfastcsv.app
set -eu

TARGET="${1:-aarch64-apple-darwin}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

NAME=superfastcsv
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ICNS="assets/macos/AppIcon.icns"

cargo build --release --target "$TARGET"

# The icon is generated once (scripts/make-icon.py) and kept in the repo;
# rebuild it if missing.
if [ ! -f "$ICNS" ]; then
    TMP="$(mktemp -d)"
    python3 scripts/make-icon.py "$TMP/icon.png"
    SET="$TMP/AppIcon.iconset"
    mkdir "$SET"
    for s in 16 32 128 256 512; do
        sips -z $s $s "$TMP/icon.png" --out "$SET/icon_${s}x${s}.png" >/dev/null
        d=$((s * 2))
        sips -z $d $d "$TMP/icon.png" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
    done
    mkdir -p "$(dirname "$ICNS")"
    iconutil -c icns "$SET" -o "$ICNS"
    rm -rf "$TMP"
fi

APP="target/$TARGET/release/$NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "target/$TARGET/release/$NAME" "$APP/Contents/MacOS/$NAME"
# The headless CLI travels inside the bundle.
cp "target/$TARGET/release/$NAME-cli" "$APP/Contents/MacOS/$NAME-cli"
cp "$ICNS" "$APP/Contents/Resources/AppIcon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>$NAME</string>
    <key>CFBundleDisplayName</key>
    <string>$NAME</string>
    <key>CFBundleIdentifier</key>
    <string>org.superfastcsv.superfastcsv</string>
    <key>CFBundleExecutable</key>
    <string>$NAME</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.productivity</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Delimited text (CSV, TSV)</string>
            <key>CFBundleTypeRole</key>
            <string>Editor</string>
            <key>LSHandlerRank</key>
            <string>Default</string>
            <key>LSItemContentTypes</key>
            <array>
                <string>public.comma-separated-values-text</string>
                <string>public.tab-separated-values-text</string>
                <string>public.delimited-values-text</string>
                <string>public.plain-text</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
PLIST

# Ad-hoc signature so the bundle (binary + Info.plist) is sealed; this is
# not a Developer ID signature, so other Macs still show a first-run warning.
codesign --force --sign - "$APP/Contents/MacOS/$NAME-cli"
codesign --force --sign - "$APP"
echo "Built $APP"
