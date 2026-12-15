#!/bin/sh
# Télécharge ce que l'app iOS embarque, dans ios/vendor (non versionné) :
# - Python pour iOS (BeeWare Python-Apple-support) ;
# - yt-dlp, yt-dlp-ejs (défis JavaScript de YouTube) et certifi (certificats HTTPS), en Python pur.
set -eu
cd "$(dirname "$0")/.."

PY_TAG=3.14-b14
PY_ARCHIVE=Python-3.14-iOS-support.b14.tar.gz

mkdir -p vendor
if [ ! -d vendor/Python.xcframework ]; then
    echo "Python pour iOS ($PY_TAG)…"
    curl -fsSL -o vendor/python.tar.gz "https://github.com/beeware/Python-Apple-support/releases/download/$PY_TAG/$PY_ARCHIVE"
    tar -xzf vendor/python.tar.gz -C vendor Python.xcframework
    rm vendor/python.tar.gz
fi

echo "yt-dlp, yt-dlp-ejs et certifi…"
rm -rf vendor/app_packages vendor/venv
python3 -m venv vendor/venv
vendor/venv/bin/pip install --quiet --disable-pip-version-check --no-compile --no-deps \
    --target vendor/app_packages yt-dlp yt-dlp-ejs certifi
rm -rf vendor/venv vendor/app_packages/bin vendor/app_packages/share vendor/app_packages/*.dist-info
echo "Prêt : $(ls vendor/app_packages | tr '\n' ' ')"
