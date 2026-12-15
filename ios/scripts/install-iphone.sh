#!/bin/sh
# Compile Chope (signée avec le compte Apple Developer) et l'installe sur chaque iPhone/iPad
# branché en USB et déverrouillé. Passe par ideviceinstaller : marche même quand Xcode
# ne connaît pas encore la version d'iOS de l'appareil.
set -eu
cd "$(dirname "$0")/.."

command -v ideviceinstaller >/dev/null || brew install ideviceinstaller
[ -d vendor/Python.xcframework ] || ./scripts/fetch-deps.sh
xcodegen generate >/dev/null

# Compilation propre : les modules Python sont re-signés à chaque fois ; repartir de zéro
# évite une signature incohérente (« A signed resource has been added, modified, or deleted »).
rm -rf build/Build/Products/Release-iphoneos
xcodebuild -project Chope.xcodeproj -scheme Chope -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath build \
    -allowProvisioningUpdates -allowProvisioningDeviceRegistration -quiet build
APP=build/Build/Products/Release-iphoneos/Chope.app
codesign --verify --deep --strict "$APP"

IPA=build/Chope.ipa
rm -rf build/ipa "$IPA"
mkdir -p build/ipa/Payload
cp -R "$APP" build/ipa/Payload/
(cd build/ipa && zip -qry ../Chope.ipa Payload)

DEVICES=$(idevice_id -l)
if [ -z "$DEVICES" ]; then
    echo "Aucun iPhone/iPad branché. L'app est prête : $IPA"
    exit 1
fi
for id in $DEVICES; do
    echo "Installation sur $(ideviceinfo -u "$id" -k DeviceName)…"
    ideviceinstaller -u "$id" install "$IPA"
done
