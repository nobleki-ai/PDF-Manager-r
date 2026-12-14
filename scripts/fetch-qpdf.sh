#!/usr/bin/env bash
# Downloads QPDF 12.4.2 for this computer (macOS Apple silicon or Intel, Linux x86_64 or aarch64)
# into tools/qpdf, where PDF Manager finds it when run from the source folder. Checks its SHA-256.
#
#   scripts/fetch-qpdf.sh [macos-arm64|macos-x86_64|linux-x86_64|linux-aarch64]
#
# With no argument it picks the one for this computer. To make a package for another system,
# name it. Release page: https://github.com/qpdf/qpdf/releases/tag/v12.4.2
set -euo pipefail

VERSION=12.4.2
BASE="https://github.com/qpdf/qpdf/releases/download/v${VERSION}"

target="${1:-}"
if [ -z "$target" ]; then
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)  target=macos-arm64 ;;
    Darwin-x86_64) target=macos-x86_64 ;;
    Linux-x86_64)  target=linux-x86_64 ;;
    Linux-aarch64|Linux-arm64) target=linux-aarch64 ;;
    *) echo "Unsupported system: $(uname -s) $(uname -m)" >&2; exit 1 ;;
  esac
fi

case "$target" in
  linux-aarch64) sha=8fd9d009eb0838398180a603f2cf76531e5c68a4ecc8847598e0a1ccb1d3b600 ;;
  linux-x86_64)  sha=db367d897829f22c4198ce1094143c9d467bd6ee7dfabc44ba6f02056b24f8b1 ;;
  macos-arm64)   sha=62e46987a30ea167cbc530ccb22690aec3d8c812ed09979a941bcee92e504b79 ;;
  macos-x86_64)  sha=dd3b01f4414d198529bb0f13bba59c2f016a328bb3506695087a96fb80fc1481 ;;
  *) echo "Unknown target: $target" >&2; exit 1 ;;
esac

here="$(cd "$(dirname "$0")/.." && pwd)"
dest="${QPDF_DEST:-$here/tools/qpdf}"
zip="qpdf-${VERSION}-bin-${target}.zip"
tmp="$(mktemp -d)"
trap 'rm -r "$tmp"' EXIT

# Downloads are kept in tools/download so a second run (or a cached GitHub build) skips the download.
cache="$here/tools/download"
mkdir -p "$cache"
if [ -f "$cache/$zip" ]; then
  echo "Using the saved copy of $zip"
  cp "$cache/$zip" "$tmp/$zip"
else
  echo "Downloading $zip ..."
  curl -fL --retry 3 -o "$tmp/$zip" "$BASE/$zip"
  cp "$tmp/$zip" "$cache/$zip"
fi

if command -v sha256sum >/dev/null 2>&1; then actual="$(sha256sum "$tmp/$zip" | cut -d' ' -f1)"
else actual="$(shasum -a 256 "$tmp/$zip" | cut -d' ' -f1)"; fi
if [ "$actual" != "$sha" ]; then
  echo "Checksum mismatch for $zip: expected $sha, got $actual" >&2
  exit 1
fi

# Start from an empty folder so an older copy can't linger.
if [ -d "$dest" ]; then rm -r "$dest"; fi
mkdir -p "$dest"
unzip -q "$tmp/$zip" -d "$dest"
# Keep only what is needed to run (bin, plus lib where a package has one).
for d in "$dest"/*; do
  case "$(basename "$d")" in bin|lib) ;; *) rm -r "$d" ;; esac
done
chmod +x "$dest"/bin/* 2>/dev/null || true
# macOS marks downloaded programs as quarantined; this lets them run.
if [ "$(uname -s)" = Darwin ]; then xattr -dr com.apple.quarantine "$dest" 2>/dev/null || true; fi
echo "QPDF ${VERSION} ($target) is in $dest"
"$dest/bin/qpdf" --version | head -n 1 || true
