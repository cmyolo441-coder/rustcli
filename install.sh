#!/usr/bin/env bash
#
# rustcli installer
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/dehs05606-dotcom/rustcli/main/install.sh | bash
#
# Optional environment variables:
#   RUSTCLI_VERSION   Install a specific version tag (default: latest release)
#   RUSTCLI_INSTALL   Install directory (default: $HOME/.local/bin)

set -euo pipefail

REPO="dehs05606-dotcom/rustcli"
BIN_NAME="rustcli"
INSTALL_DIR="${RUSTCLI_INSTALL:-$HOME/.local/bin}"

# ---- helpers ---------------------------------------------------------------

info()  { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn()  { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
error() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

need() { command -v "$1" >/dev/null 2>&1 || error "'$1' is required but not installed."; }

# ---- detect platform -------------------------------------------------------

detect_target() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"

  case "$os" in
    Linux)  os="unknown-linux-gnu" ;;
    Darwin) os="apple-darwin" ;;
    *) error "Unsupported OS: $os. Try building from source with 'cargo install --git https://github.com/$REPO'." ;;
  esac

  case "$arch" in
    x86_64|amd64) arch="x86_64" ;;
    arm64|aarch64) arch="aarch64" ;;
    *) error "Unsupported architecture: $arch" ;;
  esac

  echo "${arch}-${os}"
}

# ---- resolve version -------------------------------------------------------

resolve_version() {
  if [ -n "${RUSTCLI_VERSION:-}" ]; then
    echo "$RUSTCLI_VERSION"
    return
  fi
  # Ask GitHub for the latest release tag.
  curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | grep -m1 '"tag_name"' \
    | sed -E 's/.*"tag_name" *: *"([^"]+)".*/\1/'
}

# ---- main ------------------------------------------------------------------

main() {
  need curl
  need uname
  need tar
  need install

  local target version url tmp
  target="$(detect_target)"

  info "Detected platform: $target"

  version="$(resolve_version)"
  [ -n "$version" ] || error "Could not determine the latest release. Set RUSTCLI_VERSION to install a specific tag."
  info "Installing $BIN_NAME $version"

  # Release asset naming: rustcli-<version>-<target>.tar.gz
  url="https://github.com/$REPO/releases/download/${version}/${BIN_NAME}-${version}-${target}.tar.gz"

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT

  info "Downloading $url"
  if ! curl -fsSL "$url" -o "$tmp/pkg.tar.gz"; then
    error "Download failed. This platform ($target) may not have a prebuilt binary for $version."
  fi

  tar -xzf "$tmp/pkg.tar.gz" -C "$tmp"

  mkdir -p "$INSTALL_DIR"
  install -m 0755 "$tmp/$BIN_NAME" "$INSTALL_DIR/$BIN_NAME"

  info "Installed to $INSTALL_DIR/$BIN_NAME"

  # PATH hint
  case ":$PATH:" in
    *":$INSTALL_DIR:"*) : ;;
    *)
      warn "$INSTALL_DIR is not in your PATH."
      warn "Add this line to your shell profile (~/.bashrc or ~/.zshrc):"
      printf '\n    export PATH="%s:$PATH"\n\n' "$INSTALL_DIR"
      ;;
  esac

  info "Done! Run '$BIN_NAME --help' to get started."
}

main "$@"
