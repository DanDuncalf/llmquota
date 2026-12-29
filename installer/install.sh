#!/usr/bin/env bash
# Interactive installer for LLMQuota (macOS & Linux).
# Supports choosing any combination of CLI, Rust UI (egui), C++ UI (ImGui),
# or none (Web UI only). Works offline from an extracted archive or online from
# GitHub Releases.
set -euo pipefail

REPO="DanDuncalf/llmquota"
WANT_CLI=1
WANT_EGUI=0
WANT_IMGUI=0
WANT_AUTOSTART=1
WANT_PATH=1
HAS_EXPLICIT=0
NO_LAUNCH=0
YES=0
INSTALL_DIR=""
VERSION=""
FROM_DIR=""

usage() {
  cat <<'EOF'
Usage: install.sh [options]

Options:
  --cli / --no-cli            Install or skip llmquota CLI (default: on)
  --egui / --no-egui          Install or skip Rust desktop UI (default: off)
  --imgui / --no-imgui        Install or skip C++ desktop UI (default: off)
  --web-only                  Daemon & Web UI only (sets cli/egui/imgui off)
  --all                       Install daemon, CLI, Rust UI, and C++ UI
  --autostart / --no-autostart  Enable or skip Launch at Login (default: on)
  --path / --no-path          Add install dir to shell PATH (default: on)
  --dir <path>                Override install directory
  --version <tag>             Release version/tag (default: latest)
  --from-dir <path>           Install from a local directory instead of downloading
  --no-launch                 Do not start llmquotad after installing
  --yes                       Accept defaults/flags without prompting
  -h, --help                  Show this help
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --cli) WANT_CLI=1; HAS_EXPLICIT=1 ;;
    --no-cli) WANT_CLI=0; HAS_EXPLICIT=1 ;;
    --egui) WANT_EGUI=1; HAS_EXPLICIT=1 ;;
    --no-egui) WANT_EGUI=0; HAS_EXPLICIT=1 ;;
    --imgui) WANT_IMGUI=1; HAS_EXPLICIT=1 ;;
    --no-imgui) WANT_IMGUI=0; HAS_EXPLICIT=1 ;;
    --web-only) WANT_CLI=0; WANT_EGUI=0; WANT_IMGUI=0; HAS_EXPLICIT=1 ;;
    --all) WANT_CLI=1; WANT_EGUI=1; WANT_IMGUI=1; HAS_EXPLICIT=1 ;;
    --autostart) WANT_AUTOSTART=1; HAS_EXPLICIT=1 ;;
    --no-autostart) WANT_AUTOSTART=0; HAS_EXPLICIT=1 ;;
    --path) WANT_PATH=1; HAS_EXPLICIT=1 ;;
    --no-path) WANT_PATH=0; HAS_EXPLICIT=1 ;;
    --dir) shift; INSTALL_DIR="${1:-}" ;;
    --dir=*) INSTALL_DIR="${1#*=}" ;;
    --version) shift; VERSION="${1:-}" ;;
    --version=*) VERSION="${1#*=}" ;;
    --from-dir) shift; FROM_DIR="${1:-}" ;;
    --from-dir=*) FROM_DIR="${1#*=}" ;;
    --no-launch) NO_LAUNCH=1 ;;
    --yes) YES=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

OS_NAME="$(uname -s)"
ARCH_NAME="$(uname -m)"
case "$OS_NAME" in
  Darwin)
    PLATFORM="macos-arm64"
    DEFAULT_DIR="$HOME/Applications/llmquota"
    ARCHIVE_EXT="zip"
    ;;
  Linux)
    PLATFORM="linux-x64"
    DEFAULT_DIR="$HOME/.local/share/llmquota/bin"
    ARCHIVE_EXT="tar.gz"
    ;;
  *)
    echo "Unsupported OS: $OS_NAME (use install.ps1 on Windows)" >&2
    exit 1
    ;;
esac

if [ "$OS_NAME" = "Darwin" ] && [ "$ARCH_NAME" != "arm64" ]; then
  echo "Warning: release archives target macos-arm64 (detected $ARCH_NAME)." >&2
fi
if [ -z "$INSTALL_DIR" ]; then
  INSTALL_DIR="$DEFAULT_DIR"
fi

mark() {
  if [ "$1" = "1" ]; then printf "[x]"; else printf "[ ]"; fi
}

if [ "$YES" = "0" ] && [ "$HAS_EXPLICIT" = "0" ]; then
  while true; do
    echo ""
    echo "LLMQuota installer (target: $INSTALL_DIR)"
    echo "  [required] Core daemon & Web UI (llmquotad)"
    echo "  [1] $(mark "$WANT_CLI") Command-line & agent tool (llmquota)"
    echo "  [2] $(mark "$WANT_EGUI") Rust native desktop UI (llmquota-egui)"
    echo "  [3] $(mark "$WANT_IMGUI") C++ native desktop UI (llmquota-imgui)"
    echo "  [4] $(mark "$WANT_AUTOSTART") Launch at Login"
    echo "  [5] $(mark "$WANT_PATH") Add install folder to PATH"
    echo ""
    printf "Toggle 1-5, 'a' all, 'w' web-only, Enter install, 'q' cancel: "
    IFS= read -r choice || choice=""
    choice="$(printf '%s' "$choice" | tr '[:upper:]' '[:lower:]')"
    case "$choice" in
      "") break ;;
      1) WANT_CLI=$((1 - WANT_CLI)) ;;
      2) WANT_EGUI=$((1 - WANT_EGUI)) ;;
      3) WANT_IMGUI=$((1 - WANT_IMGUI)) ;;
      4) WANT_AUTOSTART=$((1 - WANT_AUTOSTART)) ;;
      5) WANT_PATH=$((1 - WANT_PATH)) ;;
      a) WANT_CLI=1; WANT_EGUI=1; WANT_IMGUI=1 ;;
      w) WANT_CLI=0; WANT_EGUI=0; WANT_IMGUI=0 ;;
      q) echo "Cancelled."; exit 0 ;;
      *) echo "Unknown choice: $choice" ;;
    esac
  done
fi

download() {
  local url="$1" out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$out"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$out" "$url"
  else
    echo "Neither curl nor wget is installed." >&2
    exit 1
  fi
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TMP_DIR=""
cleanup() {
  if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

if [ -n "$FROM_DIR" ]; then
  SRC_DIR="$(cd "$FROM_DIR" && pwd)"
elif [ -f "$SCRIPT_DIR/llmquotad" ]; then
  SRC_DIR="$SCRIPT_DIR"
else
  TMP_DIR="$(mktemp -d)"
  if [ -z "$VERSION" ]; then
    echo "Looking up latest LLMQuota release..."
    API_URL="https://api.github.com/repos/$REPO/releases/latest"
    if command -v curl >/dev/null 2>&1; then
      VERSION="$(curl -fsSL -H 'User-Agent: llmquota-installer' "$API_URL" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
    else
      VERSION="$(wget -qO- --header='User-Agent: llmquota-installer' "$API_URL" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
    fi
  fi
  if [ -z "$VERSION" ]; then
    echo "Could not determine latest release tag. Pass --version <tag>." >&2
    exit 1
  fi
  VER_NUM="${VERSION#v}"
  TAG="v$VER_NUM"
  ASSET="llmquota-$VER_NUM-$PLATFORM.$ARCHIVE_EXT"
  URL="https://github.com/$REPO/releases/download/$TAG/$ASSET"
  echo "Downloading $URL ..."
  download "$URL" "$TMP_DIR/$ASSET"
  mkdir -p "$TMP_DIR/extract"
  if [ "$ARCHIVE_EXT" = "zip" ]; then
    unzip -q "$TMP_DIR/$ASSET" -d "$TMP_DIR/extract"
  else
    tar xzf "$TMP_DIR/$ASSET" -C "$TMP_DIR/extract"
  fi
  FOUND_BIN="$(find "$TMP_DIR/extract" -type f -name llmquotad | head -n 1)"
  if [ -z "$FOUND_BIN" ]; then
    echo "llmquotad was not found inside $ASSET" >&2
    exit 1
  fi
  SRC_DIR="$(dirname "$FOUND_BIN")"
fi

if [ ! -f "$SRC_DIR/llmquotad" ]; then
  echo "llmquotad not found in $SRC_DIR" >&2
  exit 1
fi

if [ -x "$INSTALL_DIR/llmquotad" ]; then
  echo "Stopping existing LLMQuota daemon..."
  "$INSTALL_DIR/llmquotad" --stop || true
fi

mkdir -p "$INSTALL_DIR"

INSTALLED=()
copy_bin() {
  local name="$1"
  if [ -f "$SRC_DIR/$name" ]; then
    cp "$SRC_DIR/$name" "$INSTALL_DIR/$name"
    chmod +x "$INSTALL_DIR/$name"
    INSTALLED+=("$name")
  elif [ "$name" = "llmquotad" ]; then
    echo "Required binary missing: $SRC_DIR/$name" >&2
    exit 1
  else
    echo "Warning: skipping $name (not present in $SRC_DIR)" >&2
  fi
}

copy_bin "llmquotad"
[ "$WANT_CLI" = "1" ] && copy_bin "llmquota"
[ "$WANT_EGUI" = "1" ] && copy_bin "llmquota-egui"
[ "$WANT_IMGUI" = "1" ] && copy_bin "llmquota-imgui"

for extra in README.md LICENSE LICENSE.md LICENSE.txt; do
  [ -f "$SRC_DIR/$extra" ] && cp "$SRC_DIR/$extra" "$INSTALL_DIR/$extra"
done
if [ -f "$SRC_DIR/skills/llmquota/SKILL.md" ]; then
  mkdir -p "$INSTALL_DIR/skills/llmquota"
  cp "$SRC_DIR/skills/llmquota/SKILL.md" "$INSTALL_DIR/skills/llmquota/SKILL.md"
fi

if [ "$OS_NAME" = "Darwin" ] && command -v xattr >/dev/null 2>&1; then
  xattr -dr com.apple.quarantine "$INSTALL_DIR" 2>/dev/null || true
fi

if [ "$OS_NAME" = "Linux" ]; then
  APPS_DIR="$HOME/.local/share/applications"
  mkdir -p "$APPS_DIR"
  if [ "$WANT_EGUI" = "1" ] && [ -x "$INSTALL_DIR/llmquota-egui" ]; then
    cat > "$APPS_DIR/llmquota-egui.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LLMQuota (Rust UI)
Exec="$INSTALL_DIR/llmquota-egui"
Terminal=false
Categories=Utility;Development;
EOF
  fi
  if [ "$WANT_IMGUI" = "1" ] && [ -x "$INSTALL_DIR/llmquota-imgui" ]; then
    cat > "$APPS_DIR/llmquota-imgui.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LLMQuota (C++ UI)
Exec="$INSTALL_DIR/llmquota-imgui"
Terminal=false
Categories=Utility;Development;
EOF
  fi
fi

if [ "$WANT_PATH" = "1" ]; then
  LINE="export PATH=\"$INSTALL_DIR:\$PATH\""
  SHELL_NAME="$(basename "${SHELL:-sh}")"
  if [ "$SHELL_NAME" = "zsh" ]; then
    RC_FILE="$HOME/.zshrc"
  else
    RC_FILE="$HOME/.bashrc"
  fi
  if [ -f "$RC_FILE" ] && grep -Fq "$INSTALL_DIR" "$RC_FILE"; then
    :
  else
    printf '\n# LLMQuota\n%s\n' "$LINE" >> "$RC_FILE"
    echo "Added $INSTALL_DIR to PATH in $RC_FILE (open a new shell to use it)."
  fi
fi

if [ "$WANT_AUTOSTART" = "1" ]; then
  echo "Enabling Launch at Login..."
  "$INSTALL_DIR/llmquotad" --autostart on
fi

if [ "$NO_LAUNCH" = "0" ]; then
  echo "Starting LLMQuota..."
  "$INSTALL_DIR/llmquotad" --launch
fi

echo ""
echo "Installed to: $INSTALL_DIR"
echo "Binaries:     ${INSTALLED[*]}"
echo "Web UI:       http://127.0.0.1:8787"
