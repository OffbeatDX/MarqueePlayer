#!/usr/bin/env bash
# Sign the AppImage from a GitHub draft locally. No upload or publication.
set -euo pipefail

tag=${1:-}
if [[ $tag == --check && $# != 1 ]] || (( $# > 2 )) ||
   [[ $tag != --check && ! $tag =~ ^v[0-9]{4}\.[0-9]{1,2}\.[0-9]{1,2}\.[0-9]{1,5}$ ]]; then
    echo "Usage: $0 --check | vYYYY.M.D.count [downloaded-image]" >&2
    exit 2
fi
download=${2:-}
if [[ -n $download ]]; then download=$(realpath -e "$download"); fi
cd "$(dirname "$0")/../.."
fingerprint=$(gpg --batch --with-colons --show-keys packaging/linux/release-key.asc |
    awk -F: '$1=="pub" {primary=1} $1=="fpr" && primary {print $10; primary=0}')
if [[ ! $fingerprint =~ ^[0-9A-F]{40}$ ]]; then
    echo 'Expected one primary key in packaging/linux/release-key.asc.' >&2
    exit 1
fi

# The token serial in field 15 distinguishes a card stub from a local private key.
# Force that exact signing subkey so GnuPG cannot fall back to another one.
slot=$(gpg --with-colons --card-status | awk -F: '$1 == "fpr" { print $2 }')
subkey=$(gpg --batch --with-colons --list-secret-keys "$fingerprint" | awk -F: '
    $1 == "ssb" { card = $2 !~ /[erdi]/ && $12 ~ /s/ && $15 ~ /^[0-9A-F]+$/ }
    $1 == "fpr" && card { print $10; card = 0 }
')
if [[ ! $subkey =~ ^[0-9A-F]{40}$ || $subkey != "$slot" ]]; then
    echo 'Expected one usable signing subkey on the connected YubiKey.' >&2
    exit 1
fi
# OpenPGP UIF byte 1 or 2 requires touch per operation. Reject off and cached touch.
policy=$(gpg-connect-agent 'SCD SERIALNO' 'SCD GETATTR UIF-1' /bye)
if ! grep -Eq '^S UIF-1 %0[12]' <<< "$policy"; then
    echo 'Enable touch for every OpenPGP signature on the YubiKey first.' >&2
    exit 1
fi
if [[ $tag == --check ]]; then
    echo "Signing key $subkey is on the connected card with touch enabled."
    exit 0
fi

repo=OffbeatDX/MarqueePlayer
image="MarqueePlayer-${tag#v}-x86_64.AppImage"
out="dist/$image.asc"
if [[ -e $out || -L $out ]]; then
    echo "Refusing to overwrite $out" >&2
    exit 1
fi
mkdir -p dist
work=$(mktemp -d dist/.sign.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
gh release view "$tag" --repo "$repo" --json isDraft,assets > "$work/release.json"
digest=$(jq -er --arg name "$image" '
    select(.isDraft and all(.assets[]; .name != ($name + ".asc")))
    | .assets[] | select(.name == $name) | .digest
    | select(test("^sha256:[0-9a-f]{64}$")) | ltrimstr("sha256:")
' "$work/release.json") || {
    echo "Expected an unsigned draft with a SHA-256 digest for $image." >&2
    exit 1
}
if [[ -n $download ]]; then
    cp "$download" "$work/$image"
else
    gh release download "$tag" --repo "$repo" --pattern "$image" --dir "$work"
fi
echo "$digest  $work/$image" | sha256sum --check
echo "Signing $image with $subkey. Touch the YubiKey when it flashes."
if command -v notify-send >/dev/null; then
    notify-send -u critical -t 15000 "Marquee Player $tag" "Touch your YubiKey when it flashes to sign the AppImage." || true
fi
gpg --local-user "$subkey!" --armor --detach-sign "$work/$image"
gpg --batch --assert-signer "$fingerprint" --verify "$work/$image.asc" "$work/$image"
ln "$work/$image.asc" "$out"
if [[ -z $download ]]; then
    echo "Verified $out. To attach it to the draft, run"
    echo "gh release upload $tag --repo $repo $out"
fi
