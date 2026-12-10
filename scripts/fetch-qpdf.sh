#!/usr/bin/env bash
# Downloads QPDF 12.4.3 for this computer (macOS Apple silicon or Intel, Linux x86_64 or aarch64)
# into tools/qpdf, where PDF Manager finds it when run from the source folder. Checks its SHA-256.
#
#   scripts/fetch-qpdf.sh [macos-arm64|macos-x86_64|linux-x86_64|linux-aarch64]
#
# With no argument it picks the one for this computer. To make a package for another system,
# name it. Release page: https://github.com/qpdf/qpdf/releases/tag/v12.4.3
set -euo pipefail

VERSION=12.4.3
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
  linux-aarch64) sha=6141a6ab3e94f48de878748981c3a14601f56d504fca972fea642dc17595d67d ;;
  linux-x86_64)  sha=03de273657212297dd27d1c7d827e30b181a96dac7f0ce8466f20b38455c1781 ;;
  macos-arm64)   sha=037bd95c5ebce1fea87ee4da7e4c03a0fa1dd3aba048965e0fd666280154f7bb ;;
  macos-x86_64)  sha=0cb25c87144b084f4b964c032490c89d4af174cd6fde58204194250726f29778 ;;
  *) echo "Unknown target: $target" >&2; exit 1 ;;
esac

here="$(cd "$(dirname "$0")/.." && pwd)"
dest="${QPDF_DEST:-$here/tools/qpdf}"
zip="qpdf-${VERSION}-bin-${target}.zip"
tmp="$(mktemp -d)"
trap 'rm -r "$tmp"' EXIT

echo "Downloading $zip ..."
curl -fL --retry 3 -o "$tmp/$zip" "$BASE/$zip"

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
chmod +x "$dest"/bin/* 2>/dev/null || true
# macOS marks downloaded programs as quarantined; this lets them run.
if [ "$(uname -s)" = Darwin ]; then xattr -dr com.apple.quarantine "$dest" 2>/dev/null || true; fi
echo "QPDF ${VERSION} ($target) is in $dest"
"$dest/bin/qpdf" --version | head -n 1 || true
