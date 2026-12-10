#!/usr/bin/env bash
# Builds PDF Manager in release mode for this computer and packs it with QPDF:
#
#   scripts/package.sh [macos-arm64|macos-x86_64|linux-x86_64|linux-aarch64]
#
# Result: dist/pdfmanager-<target>.tar.gz holding `pdfmanager` and the `qpdf` folder, which the
# program finds next to itself. Build each target on a matching computer.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
target="${1:-}"
if [ -z "$target" ]; then
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=macos-arm64 ;; Darwin-x86_64) target=macos-x86_64 ;;
    Linux-x86_64) target=linux-x86_64 ;; Linux-aarch64|Linux-arm64) target=linux-aarch64 ;;
    *) echo "Unsupported system" >&2; exit 1 ;;
  esac
fi
stage="dist/pdfmanager-$target"
mkdir -p "$stage"
QPDF_DEST="$stage/qpdf" scripts/fetch-qpdf.sh "$target"
cargo build --release
cp target/release/pdfmanager "$stage/"
tar -C dist -czf "dist/pdfmanager-$target.tar.gz" "pdfmanager-$target"
echo "Made dist/pdfmanager-$target.tar.gz"
