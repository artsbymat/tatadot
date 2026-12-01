#!/usr/bin/env bash
set -euo pipefail

usage() {
  printf '%s\n' 'Usage: bash install.sh [OWNER/REPO] [vX.Y.Z]' \
    'Without OWNER/REPO, download from artsbymat/tatadot.' \
    'Without a version, install the latest release. BINDIR defaults to $HOME/.local/bin.'
}

fail() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

if [[ "${1:-}" == --help || "${1:-}" == -h ]]; then
  usage
  exit 0
fi
if (($# > 2)); then
  usage >&2
  exit 1
fi

repo="${1:-artsbymat/tatadot}"
tag="${2:-}"
if [[ ! "$repo" =~ ^[A-Za-z0-9_-]+/[A-Za-z0-9._-]+$ || "${repo#*/}" == . || "${repo#*/}" == .. ]]; then
  fail 'Specify the GitHub repository as OWNER/REPO.'
fi

os="$(uname -s)"
arch="$(uname -m)"
case "$os/$arch" in
Linux/x86_64) target="x86_64-unknown-linux-gnu" ;;
Linux/aarch64 | Linux/arm64) target="aarch64-unknown-linux-gnu" ;;
Darwin/x86_64) target="x86_64-apple-darwin" ;;
Darwin/arm64 | Darwin/aarch64) target="aarch64-apple-darwin" ;;
*) fail "Unsupported platform '$os/$arch'. Download a release archive or build from source." ;;
esac

for tool in curl tar awk mktemp install git; do
  command -v "$tool" >/dev/null || fail "Missing command: $tool"
done
if command -v sha256sum >/dev/null; then
  sha256_check() { sha256sum --check --status; }
elif command -v shasum >/dev/null; then
  sha256_check() { shasum -a 256 --check --status; }
else
  fail "Missing command: sha256sum or shasum"
fi

github="https://github.com/$repo"
curl_options=(--fail --silent --show-error --location --retry 3 --proto '=https' --proto-redir '=https')
if [[ -z "$tag" ]]; then
  release_url=$(curl "${curl_options[@]}" --output /dev/null \
    --write-out '%{url_effective}' "$github/releases/latest") ||
    fail "Cannot find a published release for $repo."
  tag=${release_url##*/}
fi
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Expected a release tag such as v0.1.0, got '$tag'."

tmp_dir=$(mktemp -d)
trap 'rm -rf -- "$tmp_dir"' EXIT

archive="tatadot-$tag-$target.tar.gz"
base_url="$github/releases/download/$tag"
curl "${curl_options[@]}" --output "$tmp_dir/$archive" "$base_url/$archive"
curl "${curl_options[@]}" --output "$tmp_dir/SHA256SUMS" "$base_url/SHA256SUMS"

checksum=$(awk -v archive="$archive" 'NF == 2 && $2 == archive { print $1 }' "$tmp_dir/SHA256SUMS")
[[ "$checksum" =~ ^[[:xdigit:]]{64}$ ]] || fail "Missing or invalid checksum for $archive."
printf '%s  %s\n' "$checksum" "$archive" |
  (cd "$tmp_dir" && sha256_check) || fail "Checksum mismatch for $archive."

tar -xOzf "$tmp_dir/$archive" -- tatadot >"$tmp_dir/tatadot"
chmod 755 "$tmp_dir/tatadot"
"$tmp_dir/tatadot" --version >/dev/null || fail 'The released binary could not run on this system.'

bin_dir="${BINDIR:-$HOME/.local/bin}"
install -d -- "$bin_dir"
install -m 755 -- "$tmp_dir/tatadot" "$bin_dir/tatadot"
printf 'Installed tatadot %s to %s/tatadot\n' "$tag" "$bin_dir"
case ":${PATH:-}:" in
*":$bin_dir:"*) ;;
*) printf 'Add %s to PATH to use the tatadot command.\n' "$bin_dir" ;;
esac
