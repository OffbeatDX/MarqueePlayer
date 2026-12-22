#!/usr/bin/env bash
# Check both makepkg outputs before submitting the recipes. No installation or display needed.
set -euo pipefail

packages=(marqueeplayer marqueeplayer-bin)
if [[ ${1:-} == --bin-only ]]; then
    packages=(marqueeplayer-bin)
    shift
fi
cd "${1:-$(dirname "$0")}"
version=$(awk '$1 == "pkgver" {print $3}' "${packages[0]}/.SRCINFO")
id=app.marqueeplayer.MarqueePlayer
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for pkg in "${packages[@]}"; do
    echo "Checking $pkg $version"
    (cd "$pkg" && makepkg --printsrcinfo | diff -u .SRCINFO -)
    archive=$(cd "$pkg" && makepkg --packagelist)
    mkdir "$work/$pkg"
    bsdtar -xf "$archive" -C "$work/$pkg" usr
    (
        cd "$work/$pkg/usr"
        [[ $(bin/marqueeplayer --version) == "Marquee Player $version" ]]
        [[ bin/marqueeplayer -ef bin/MarqueePlayer ]]
        [[ ! -e lib && ! -e share/fonts ]]
        desktop-file-validate "share/applications/$id.desktop"
        appstreamcli validate --no-net "share/metainfo/$id.metainfo.xml"
        grep -Fq "<release version=\"$version\"" "share/metainfo/$id.metainfo.xml"
        test -s "share/icons/hicolor/256x256/apps/$id.png"
        [[ share/icons/hicolor/256x256/apps/marqueeplayer.png -ef "share/icons/hicolor/256x256/apps/$id.png" ]]
        test -s share/doc/marquee-player/LICENSE.txt
        grep -Fq "Marquee Player $version: third-party notices" share/doc/marquee-player/THIRD-PARTY-NOTICES.txt
        find . -type f -o -type l | sort > "$work/$pkg.files"
    )
done
if (( ${#packages[@]} == 2 )); then
    diff -u "$work/marqueeplayer.files" "$work/marqueeplayer-bin.files"
fi
echo "Arch package checks passed."
