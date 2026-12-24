#!/usr/bin/env bash
# Builds Thermo and installs it for the current user. No root needed.
#   ./scripts/install.sh              build and install, or update
#   ./scripts/install.sh --uninstall  remove everything this script installed
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"

BIN="${HOME}/.local/bin/thermo"
DESKTOP="${DATA_DIR}/applications/thermo.desktop"
PNG="${DATA_DIR}/icons/hicolor/256x256/apps/thermo.png"
SVG="${DATA_DIR}/icons/hicolor/scalable/apps/thermo.svg"
# Omarchy lays this folder over its own Papercraft icon set and draws the icon in the theme's colors.
PAPERCRAFT="${HOME}/.config/omarchy/icons/papercraft/thermo.svg.tpl"
SKILL="${HOME}/.agents/skills/thermo/SKILL.md"

refresh_desktop() {
  # Redraws the icon set already in use; never picks a different one.
  local set
  if command -v omarchy >/dev/null && set="$(omarchy icons current --id 2>/dev/null)" && [[ -n "${set}" ]]; then
    omarchy icons set "${set}" || echo "Couldn't refresh Omarchy's icons. They'll update when you next change theme."
  fi
  if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$(dirname "${DESKTOP}")" >/dev/null 2>&1 || true
  fi
}

case "${1:-}" in
  "") ;;
  --uninstall)
    if [[ -f "${SKILL}" && -x "${BIN}" ]]; then
      "${BIN}" skill uninstall || true
    fi
    rm -f "${BIN}" "${DESKTOP}" "${PNG}" "${PAPERCRAFT}"
    refresh_desktop
    echo "Thermo is uninstalled. Your settings are still in ~/.config/thermo."
    exit 0
    ;;
  *)
    echo "Usage: $0 [--uninstall]" >&2
    exit 1
    ;;
esac

if ! command -v cargo >/dev/null; then
  echo "Thermo is built with Rust, which isn't installed. On Omarchy, run: omarchy install dev env rust" >&2
  echo "Then open a new terminal and try again." >&2
  exit 1
fi

echo "==> Building Thermo (the first build takes a few minutes)..."
cargo build --release --locked --manifest-path "${REPO_ROOT}/Cargo.toml" --target-dir "${REPO_ROOT}/target"

echo "==> Installing..."
install -Dm755 "${REPO_ROOT}/target/release/thermo" "${BIN}"
mkdir -p "$(dirname "${DESKTOP}")"
sed "s|__THERMO_BIN__|${BIN}|g" "${REPO_ROOT}/assets/thermo.desktop" >"${DESKTOP}"
install -Dm644 "${REPO_ROOT}/assets/thermo.png" "${PNG}"

if command -v omarchy >/dev/null; then
  # Earlier versions left a plain file here, which would keep Omarchy from drawing the icon.
  if [[ -f "${SVG}" && ! -L "${SVG}" ]]; then
    rm -f "${SVG}"
  fi
  install -Dm644 "${REPO_ROOT}/assets/thermo.svg.tpl" "${PAPERCRAFT}"
fi
refresh_desktop

# The agent skill is optional; once installed, keep it in step with the commands.
if [[ -f "${SKILL}" ]]; then
  "${BIN}" skill install || true
fi

echo "==> Done. Open Thermo from the app launcher, or run: thermo"
if [[ ! -f "${SKILL}" ]]; then
  echo "    To let your coding agents control the thermostat: thermo skill install"
fi
