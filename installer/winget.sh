#!/bin/sh
# Makes the files that put a release on winget: sh installer/winget.sh <version> <SHA-256 of Koannecta-Setup.exe> <folder>
set -e
V=$1; H=$(echo "$2" | tr a-f A-F); D=$3; I=M4TDOA.Koannecta; U=https://github.com/M4TDOA/Koannecta; S=1.6.0
mkdir -p "$D"
head() { printf '# yaml-language-server: $schema=https://aka.ms/winget-manifest.%s.%s.schema.json\nPackageIdentifier: %s\nPackageVersion: %s\n' "$1" $S $I "$V"; }
{ head version; printf 'DefaultLocale: en-US\nManifestType: version\nManifestVersion: %s\n' $S; } > "$D/$I.yaml"
{ head installer; cat <<Y
InstallerType: nullsoft
Scope: user
MinimumOSVersion: 10.0.17763.0
UpgradeBehavior: install
Installers:
- Architecture: x64
  InstallerUrl: $U/releases/download/v$V/Koannecta-Setup.exe
  InstallerSha256: $H
ManifestType: installer
ManifestVersion: $S
Y
} > "$D/$I.installer.yaml"
{ head defaultLocale; cat <<Y
PackageLocale: en-US
Publisher: M4TDOA
PublisherUrl: https://github.com/M4TDOA
PublisherSupportUrl: $U/issues
PackageName: Koannecta
PackageUrl: https://m4tdoa.github.io/Koannecta/
License: MIT
LicenseUrl: $U/blob/main/LICENSE
ShortDescription: One app for the settings of gaming mice, keyboards, headsets, lights and displays from every brand.
Tags:
- gaming
- keyboard
- mouse
- openrgb
- rgb
ReleaseNotesUrl: $U/releases/tag/v$V
ManifestType: defaultLocale
ManifestVersion: $S
Y
} > "$D/$I.locale.en-US.yaml"
