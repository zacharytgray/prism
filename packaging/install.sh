#!/usr/bin/env bash
#
# Prism manual installer.
#
# Builds the release binary, installs it to ~/.local/bin, installs the systemd user units
# (daemon + rotation timer), the .desktop entry, and the tray/app icon. Idempotent: re-running
# upgrades in place. Nothing is written outside $HOME; no root required.
#
# Usage:
#   ./packaging/install.sh              # build + install + enable daemon & timer
#   ./packaging/install.sh --no-build   # skip the build (install an already-built binary)
#   ./packaging/install.sh --no-enable  # install but do not enable/start systemd units
#   ./packaging/install.sh --uninstall  # remove everything Prism installed (keeps your config)

set -euo pipefail

# ── Resolve paths ────────────────────────────────────────────────────────────
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

BIN_DIR="${HOME}/.local/bin"
UNIT_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"
DESKTOP_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/applications"
ICON_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/icons/hicolor"

BINARY_NAME="prism"
# The crate lives in src-tauri/, but a workspace Cargo.toml at the repo root makes cargo emit
# artifacts to the workspace-root target/. Resolve robustly: prefer the workspace-root target,
# fall back to a per-crate target/ in case the workspace layout changes.
if [[ -f "${REPO_DIR}/target/release/${BINARY_NAME}" ]]; then
  RELEASE_BIN="${REPO_DIR}/target/release/${BINARY_NAME}"
elif [[ -f "${REPO_DIR}/src-tauri/target/release/${BINARY_NAME}" ]]; then
  RELEASE_BIN="${REPO_DIR}/src-tauri/target/release/${BINARY_NAME}"
else
  RELEASE_BIN="${REPO_DIR}/target/release/${BINARY_NAME}"
fi

DO_BUILD=1
DO_ENABLE=1
DO_UNINSTALL=0

for arg in "$@"; do
  case "$arg" in
    --no-build)   DO_BUILD=0 ;;
    --no-enable)  DO_ENABLE=0 ;;
    --uninstall)  DO_UNINSTALL=1 ;;
    -h|--help)
      sed -n '3,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *) echo "prism install: unknown argument '$arg'" >&2; exit 2 ;;
  esac
done

log()  { printf '\033[1;36m::\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m!!\033[0m %s\n' "$*" >&2; }

# ── Uninstall path ───────────────────────────────────────────────────────────
if [[ "${DO_UNINSTALL}" -eq 1 ]]; then
  log "Uninstalling Prism (config at ~/.config/prism is preserved)."
  systemctl --user disable --now prism.service 2>/dev/null || true
  systemctl --user disable --now prism-rotate.timer 2>/dev/null || true
  systemctl --user stop prism-rotate.service 2>/dev/null || true
  "${BIN_DIR}/${BINARY_NAME}" quit 2>/dev/null || true

  rm -f "${BIN_DIR}/${BINARY_NAME}"
  rm -f "${UNIT_DIR}/prism.service" \
        "${UNIT_DIR}/prism-rotate.service" \
        "${UNIT_DIR}/prism-rotate.timer"
  rm -rf "${UNIT_DIR}/prism-rotate.timer.d"
  rm -f "${DESKTOP_DIR}/prism.desktop"
  rm -f "${ICON_DIR}/256x256/apps/prism.png" \
        "${ICON_DIR}/48x48/apps/prism.png" \
        "${ICON_DIR}/32x32/apps/prism.png"
  systemctl --user daemon-reload 2>/dev/null || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    gtk-update-icon-cache -f -t "${ICON_DIR}" 2>/dev/null || true
  command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "${DESKTOP_DIR}" 2>/dev/null || true
  log "Uninstall complete."
  exit 0
fi

# ── Build ────────────────────────────────────────────────────────────────────
# IMPORTANT: build through the Tauri CLI, not raw `cargo build --release`. A plain cargo build
# embeds the frontend assets but still resolves the webview to the dev URL (http://localhost:1420),
# so the window shows "Could not connect to localhost". `tauri build` sets the production env so
# the webview loads the embedded assets. `--no-bundle` skips deb/AppImage packaging (binary only).
if [[ "${DO_BUILD}" -eq 1 ]]; then
  log "Installing frontend deps (npm)..."
  ( cd "${REPO_DIR}" && npm install )

  log "Building release binary via Tauri CLI (runs the frontend build itself)..."
  ( cd "${REPO_DIR}" && node_modules/.bin/tauri build --no-bundle )
fi

if [[ ! -x "${RELEASE_BIN}" ]]; then
  warn "Release binary not found at ${RELEASE_BIN}."
  warn "Run without --no-build, or build first with: (cd src-tauri && cargo build --release)"
  exit 1
fi

# ── Install binary ───────────────────────────────────────────────────────────
log "Installing binary -> ${BIN_DIR}/${BINARY_NAME}"
mkdir -p "${BIN_DIR}"
install -m 0755 "${RELEASE_BIN}" "${BIN_DIR}/${BINARY_NAME}"

case ":${PATH}:" in
  *":${BIN_DIR}:"*) ;;
  *) warn "${BIN_DIR} is not on your PATH. Add it to your shell profile." ;;
esac

# ── Install systemd user units ───────────────────────────────────────────────
log "Installing systemd user units -> ${UNIT_DIR}"
mkdir -p "${UNIT_DIR}"
install -m 0644 "${SCRIPT_DIR}/prism.service"        "${UNIT_DIR}/prism.service"
install -m 0644 "${SCRIPT_DIR}/prism-rotate.service" "${UNIT_DIR}/prism-rotate.service"
install -m 0644 "${SCRIPT_DIR}/prism-rotate.timer"   "${UNIT_DIR}/prism-rotate.timer"

# ── Install desktop entry ────────────────────────────────────────────────────
log "Installing desktop entry -> ${DESKTOP_DIR}/prism.desktop"
mkdir -p "${DESKTOP_DIR}"
install -m 0644 "${SCRIPT_DIR}/prism.desktop" "${DESKTOP_DIR}/prism.desktop"

# ── Install icons ────────────────────────────────────────────────────────────
log "Installing icons -> ${ICON_DIR}"
for size in 256 48 32; do
  src="${REPO_DIR}/src-tauri/icons/${size}x${size}.png"
  [[ "${size}" == "256" ]] && src="${REPO_DIR}/src-tauri/icons/256x256.png"
  if [[ -f "${src}" ]]; then
    mkdir -p "${ICON_DIR}/${size}x${size}/apps"
    install -m 0644 "${src}" "${ICON_DIR}/${size}x${size}/apps/prism.png"
  fi
done
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
  gtk-update-icon-cache -f -t "${ICON_DIR}" 2>/dev/null || true
command -v update-desktop-database >/dev/null 2>&1 && \
  update-desktop-database "${DESKTOP_DIR}" 2>/dev/null || true

# ── Enable units ─────────────────────────────────────────────────────────────
log "Reloading systemd user daemon."
systemctl --user daemon-reload

if [[ "${DO_ENABLE}" -eq 1 ]]; then
  # Seed Wayland/session env into the user manager so the daemon can talk to the compositor.
  systemctl --user import-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP HYPRLAND_INSTANCE_SIGNATURE 2>/dev/null || true

  log "Enabling + starting prism.service (GUI daemon + tray)."
  systemctl --user enable --now prism.service || \
    warn "Could not start prism.service now (no graphical session?). It will start on next login."

  log "Enabling + starting prism-rotate.timer (rotation poll)."
  systemctl --user enable --now prism-rotate.timer || \
    warn "Could not start prism-rotate.timer."
else
  log "Skipping unit enable (--no-enable). Enable later with:"
  echo "    systemctl --user enable --now prism.service prism-rotate.timer"
fi

log "Done. Tray icon should appear in waybar. CLI: 'prism status', 'prism toggle', 'prism next'."
log "waybar fallback module: see packaging/waybar-custom-prism.jsonc"
