#!/bin/sh
# Installs the latest fluidterm release binary to ~/.local/bin (no Rust needed).
set -eu
REPO="jackjerrold/fluidterm"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)          T=x86_64-unknown-linux-gnu ;;
  Linux-aarch64|Linux-arm64) T=aarch64-unknown-linux-gnu ;;
  Darwin-arm64)          T=aarch64-apple-darwin ;;
  Darwin-x86_64)         T=x86_64-apple-darwin ;;
  *) echo "No prebuilt binary for $(uname -s)-$(uname -m). Try: cargo install --git https://github.com/$REPO" >&2; exit 1 ;;
esac

DEST="${FLUIDTERM_DIR:-$HOME/.local/bin}"
mkdir -p "$DEST"
curl -fsSL "https://github.com/$REPO/releases/latest/download/fluidterm-$T.tar.gz" | tar -xz -C "$DEST" fluidterm
chmod +x "$DEST/fluidterm"
echo "Installed to $DEST/fluidterm"
case ":$PATH:" in *":$DEST:"*) ;; *) echo "Add $DEST to your PATH, or run it with: $DEST/fluidterm" ;; esac
echo "Run: fluidterm"
