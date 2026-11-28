#!/usr/bin/env bash
set -euo pipefail

root_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root_dir"

cargo build --release -p cv-gh
mkdir -p dist

os=$(uname -s)
arch=$(uname -m)
binary="cv-gh"

case "${os}-${arch}" in
  Linux-x86_64)
    artifact="cv-gh-linux-x86_64.tar.gz"
    ;;
  Darwin-arm64|Darwin-aarch64)
    artifact="cv-gh-darwin-aarch64.tar.gz"
    ;;
  MINGW*-x86_64|MSYS*-x86_64|CYGWIN*-x86_64)
    artifact="cv-gh-windows-x86_64.tar.gz"
    binary="cv-gh.exe"
    ;;
  *)
    artifact="cv-gh-$(rustc -vV | awk '/host:/{print $2}').tar.gz"
    ;;
esac

tar -czf "dist/${artifact}" -C target/release "${binary}"
echo "Created dist/${artifact}"
