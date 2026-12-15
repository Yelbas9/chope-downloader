#!/bin/sh
# Fabrique Chope.app (target/release/Chope.app) ; avec --install, la copie dans /Applications.
set -eu
cd "$(dirname "$0")/.."

cargo build --release

APP=target/release/Chope.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/chope "$APP/Contents/MacOS/chope"

# Icône : toutes les tailles demandées par macOS, à partir de icon-256.png.
ICONSET=target/release/chope.iconset
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
    sips -z $s $s assets/icon-256.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z $d $d assets/icon-256.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/chope.icns"
rm -rf "$ICONSET"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Chope</string>
    <key>CFBundleDisplayName</key><string>Chope</string>
    <key>CFBundleIdentifier</key><string>dev.chope.mac</string>
    <key>CFBundleExecutable</key><string>chope</string>
    <key>CFBundleIconFile</key><string>chope</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>CFBundleDevelopmentRegion</key><string>fr</string>
</dict>
</plist>
EOF

codesign --force --sign - "$APP"
echo "Créé : $APP"

if [ "${1:-}" = "--install" ]; then
    rm -rf /Applications/Chope.app
    cp -R "$APP" /Applications/
    echo "Installé : /Applications/Chope.app"
fi
