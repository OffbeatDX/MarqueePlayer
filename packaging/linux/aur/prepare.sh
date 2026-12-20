#!/usr/bin/env bash
# Stage both published recipes, or just the binary recipe from a signed draft.
set -euo pipefail

draft=
if [[ ${1:-} == --bin-only && $# == 3 ]]; then
    draft=$(realpath -e "$2")
    shift 2
fi
version=${1:-}
version=${version#v}
pattern='^[1-9][0-9]{3}\.([1-9]|1[0-2])\.([1-9]|[12][0-9]|3[01])\.[1-9][0-9]{0,4}$'
if (( $# != 1 )) || [[ ! $version =~ $pattern ]] || (( ${version##*.} > 65535 )); then
    echo "Usage: $0 [--bin-only DIR] [v]YYYY.M.D.count" >&2
    exit 2
fi

here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../.."
out="$PWD/dist/aur/$version"
packages=(marqueeplayer marqueeplayer-bin)
if [[ -n $draft ]]; then
    out="$draft/recipes"
    packages=(marqueeplayer-bin)
fi
if [[ -e $out ]]; then
    echo "$out already exists. Move it aside before preparing this version again." >&2
    exit 1
fi
mkdir -p dist/aur
work=$(mktemp -d "$PWD/dist/aur/.prepare.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
export SRCDEST="$work/downloads" BUILDDIR="$work/build"
mkdir "$SRCDEST" "$BUILDDIR" "$work/recipes"

repo=OffbeatDX/MarqueePlayer
image="MarqueePlayer-$version-x86_64.AppImage"
archive="MarqueePlayer-$version.tar.gz"

# GitHub supplies the asset digest. The tag archive is generated separately.
asset_hash() {
    jq -er --arg name "$1" '.assets[] | select(.name == $name) | .digest
        | select(test("^sha256:[0-9a-f]{64}$")) | ltrimstr("sha256:")' "$work/release.json" || {
        echo "Missing asset or SHA-256 digest for $1" >&2
        exit 1
    }
}
if [[ -n $draft ]]; then
    # makepkg can check the final public URLs before the draft is visible by
    # reading the two downloaded assets from its source cache.
    cp "$draft/$image" "$draft/$image.asc" "$SRCDEST/"
    image_hash=$(sha256sum < "$SRCDEST/$image")
    image_hash=${image_hash%% *}
    sig_hash=$(sha256sum < "$SRCDEST/$image.asc")
    sig_hash=${sig_hash%% *}
    signed=true
else
    curl -fsSL "https://api.github.com/repos/$repo/releases/tags/v$version" -o "$work/release.json"
    curl -fsSL "https://github.com/$repo/archive/refs/tags/v$version.tar.gz" -o "$SRCDEST/$archive"
    image_hash=$(asset_hash "$image")
    archive_hash=$(sha256sum < "$SRCDEST/$archive")
    signed=$(jq --arg sig "$image.asc" 'any(.assets[]; .name == $sig)' "$work/release.json")
    if [[ $signed == true ]]; then
        sig_hash=$(asset_hash "$image.asc")
    elif (( $(vercmp "$version" 2026.12.19.1) > 0 )); then
        echo "Missing required detached signature for $image." >&2
        exit 1
    fi
fi
if [[ $signed == true ]]; then
    # Verify with the public key from this checkout, independent of the maintainer's keyring.
    export GNUPGHOME="$work/gnupg"
    mkdir -m700 "$GNUPGHOME"
    gpg --batch --no-autostart --import "$here/../release-key.asc"
    fingerprint=$(gpg --batch --with-colons --list-keys |
        awk -F: '$1=="pub" {primary=1} $1=="fpr" && primary {print $10; primary=0}')
    if [[ ! $fingerprint =~ ^[0-9A-F]{40}$ ]]; then
        echo 'Expected one primary key in packaging/linux/release-key.asc.' >&2
        exit 1
    fi
fi

for pkg in "${packages[@]}"; do
    mkdir "$work/recipes/$pkg"
    cd "$work/recipes/$pkg"
    cp "$here/$pkg/"{PKGBUILD,LICENSE} .
    if [[ $pkg == marqueeplayer ]]; then
        cp "$here/$pkg/arch-notices.rs" .
        hash=${archive_hash%% *}
    else
        hash=$image_hash
    fi
    # Only the first source changes with the release. Keep all other pins intact.
    sed -i -E "s/^pkgver=.*/pkgver=$version/; s/^pkgrel=.*/pkgrel=1/; /^sha256sums=/s/[a-f0-9]{64}/$hash/" PKGBUILD

    if [[ $pkg == marqueeplayer-bin ]]; then
        # A previous signed release may have been copied back into the checkout.
        sed -i '/^source+=(".*\.asc")$/,+2d' PKGBUILD
        if [[ $signed == true ]]; then
            sed -i "/^sha256sums=/a source+=(\"\${source[0]}.asc\")\nsha256sums+=('$sig_hash')\nvalidpgpkeys=('$fingerprint')" PKGBUILD
        fi
    fi
    makepkg --verifysource
    makepkg --printsrcinfo > .SRCINFO
done
cd "$here"
mv -T "$work/recipes" "$out"
echo "Ready for review in $out"
