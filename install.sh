#!/bin/sh
# Install qrterm from its GitHub releases.
#
#   curl -fsSL https://raw.githubusercontent.com/m4es7r0/qrterm/main/install.sh | sh
#
# Environment variables:
#   QRTERM_VERSION      release tag to install, e.g. v0.2.0 (default: latest release)
#   QRTERM_INSTALL_DIR  directory for the binary (default: ~/.local/bin)
#
# Supports Linux (x86_64, aarch64) and macOS (Intel, Apple Silicon).
# On Windows, download the .zip from the releases page instead.

set -eu

REPO="m4es7r0/qrterm"
RELEASES="https://github.com/$REPO/releases"

say() { printf 'qrterm: %s\n' "$*"; }
die() {
    printf 'qrterm: error: %s\n' "$*" >&2
    exit 1
}

# --- downloading -----------------------------------------------------------

if command -v curl >/dev/null 2>&1; then
    download() { curl -fsSL --retry 3 -o "$2" "$1"; }
    # The /releases/latest page redirects to /releases/tag/<tag>.
    latest_tag() {
        url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$RELEASES/latest") || return 1
        printf '%s\n' "${url##*/}"
    }
elif command -v wget >/dev/null 2>&1; then
    download() { wget -q -O "$2" "$1"; }
    latest_tag() {
        wget -q -O - "https://api.github.com/repos/$REPO/releases/latest" |
            sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1
    }
else
    die "curl or wget is required"
fi

# --- platform detection ----------------------------------------------------

detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$os" in
        Linux)
            case "$arch" in
                x86_64 | amd64) echo x86_64-unknown-linux-musl ;;
                aarch64 | arm64) echo aarch64-unknown-linux-musl ;;
                *) die "unsupported Linux architecture: $arch" ;;
            esac
            ;;
        Darwin)
            # A shell running under Rosetta reports x86_64 on Apple Silicon.
            if [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
                arch=arm64
            fi
            case "$arch" in
                x86_64) echo x86_64-apple-darwin ;;
                arm64 | aarch64) echo aarch64-apple-darwin ;;
                *) die "unsupported macOS architecture: $arch" ;;
            esac
            ;;
        MINGW* | MSYS* | CYGWIN* | Windows_NT)
            die "on Windows, download qrterm-<version>-x86_64-pc-windows-msvc.zip from $RELEASES"
            ;;
        *) die "unsupported OS: $os" ;;
    esac
}

# --- main ------------------------------------------------------------------

target=$(detect_target)

version=${QRTERM_VERSION:-}
if [ -z "$version" ]; then
    version=$(latest_tag) || true
    [ -n "$version" ] || die "could not find the latest release at $RELEASES"
fi
case "$version" in
    v*) ;;
    *) version="v$version" ;;
esac

install_dir=${QRTERM_INSTALL_DIR:-$HOME/.local/bin}

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t qrterm)
trap 'rm -rf "$tmp"' EXIT INT TERM

fetch_archive() {
    url="$RELEASES/download/$version/qrterm-$version-$1.tar.gz"
    download "$url" "$tmp/qrterm.tar.gz" 2>/dev/null
}

say "installing qrterm $version for $target"
fallback=0
if ! fetch_archive "$target"; then
    if [ "$target" = aarch64-apple-darwin ]; then
        # The Apple Silicon build can be missing when GitHub had no runner
        # for it; the Intel build runs there through Rosetta 2.
        say "no Apple Silicon build in $version, falling back to the Intel build (needs Rosetta 2)"
        target=x86_64-apple-darwin
        fallback=1
        fetch_archive "$target" || die "no macOS build found in release $version"
    else
        die "no $target build found in release $version ($RELEASES/tag/$version)"
    fi
fi

tar -xzf "$tmp/qrterm.tar.gz" -C "$tmp" qrterm || die "could not unpack the archive"
chmod 755 "$tmp/qrterm"

# Check the binary runs before replacing anything already installed.
if ! installed=$("$tmp/qrterm" --version 2>/dev/null); then
    if [ "$fallback" = 1 ]; then
        die "the Intel build needs Rosetta 2; install it with: softwareupdate --install-rosetta"
    fi
    die "the downloaded $target binary does not run on this system"
fi

mkdir -p "$install_dir" 2>/dev/null || die "cannot create $install_dir; set QRTERM_INSTALL_DIR to a writable directory"
[ -w "$install_dir" ] || die "$install_dir is not writable; set QRTERM_INSTALL_DIR to a writable directory"
mv -f "$tmp/qrterm" "$install_dir/qrterm"
say "installed $installed to $install_dir/qrterm"

case ":$PATH:" in
    *":$install_dir:"*)
        say "run: qrterm https://example.com"
        ;;
    *)
        say "$install_dir is not in your PATH; add it with:"
        case "${SHELL:-}" in
            */zsh) rc="~/.zshrc" ;;
            */fish) rc="~/.config/fish/config.fish" ;;
            *) rc="~/.bashrc" ;;
        esac
        if [ "$rc" = "~/.config/fish/config.fish" ]; then
            printf '\n    fish_add_path %s\n\n' "$install_dir"
        else
            printf '\n    echo '\''export PATH="%s:$PATH"'\'' >> %s\n\n' "$install_dir" "$rc"
        fi
        say "then open a new terminal and run: qrterm https://example.com"
        ;;
esac
