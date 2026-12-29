#!/bin/sh
# Collects the build into dist/ and makes the setup and portable zip.
set -e
cd "$(dirname "$0")/.."
R=target/x86_64-pc-windows-gnu/release
rm -rf dist; mkdir -p dist/Koannecta
cp $R/koannecta.exe dist/Koannecta/Koannecta.exe
cp $R/WebView2Loader.dll Licenses.txt LICENSE dist/Koannecta/
chmod 644 dist/Koannecta/*
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
(cd installer && makensis -V2 -DVER="$VER" koannecta.nsi)
(cd dist && zip -qr Koannecta-Portable.zip Koannecta)
(cd dist && sha256sum Koannecta-Setup.exe Koannecta-Portable.zip > SHA256SUMS.txt)
