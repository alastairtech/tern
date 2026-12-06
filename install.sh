#!/usr/bin/env bash
# Install Tern Desktop.
#
#   curl -fsSL https://raw.githubusercontent.com/alastairtech/tern/main/install.sh | bash
#
# or, from a copy of the code:  ./install.sh
#
# Builds Tern from source and installs it for you (in ~/.local, nothing system-wide but the
# login screen entry, which asks for your password once). Run it again any time to update.
# Environment: TERN_DIR (where the code goes, default ~/.local/share/tern/src),
# TERN_YES=1 (answer yes to every question), TERN_COSMIC=1 or 0 (the COSMIC apps question).
set -euo pipefail

REPO_URL="https://github.com/alastairtech/tern.git"
TERN_DIR="${TERN_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/tern/src}"

bold() { printf '\033[1m%s\033[0m\n' "$*"; }
say() { printf '\033[1;33m::\033[0m %s\n' "$*"; }
ok() { printf '\033[1;32m✓\033[0m  %s\n' "$*"; }
warn() { printf '\033[1;31m!!\033[0m %s\n' "$*" >&2; }
die() {
    warn "$*"
    exit 1
}
have() { command -v "$1" >/dev/null 2>&1; }

# Ask a yes/no question (default yes). Reads the terminal, so it works through `curl | bash`.
ask() {
    [ "${TERN_YES:-0}" = 1 ] && return 0
    local ans
    if [ -r /dev/tty ]; then
        read -r -p "$1 [Y/n] " ans </dev/tty || ans=n
    else
        return 1
    fi
    [[ -z "$ans" || "$ans" =~ ^[Yy] ]]
}

bold "Tern Desktop installer"
echo

[ "$(id -u)" -ne 0 ] || die "Run this as yourself, not as root (it asks for your password when it needs to)."
[ "$(uname -s)" = Linux ] || die "Tern runs on Linux."
have systemctl || die "Tern needs systemd (it runs as a systemd user session)."

# --- packages -------------------------------------------------------------------------------
# Needed: niri (the compositor), Rust (to build), git, and the libraries Tern builds against.
# Recommended: what the bar, menus and settings use (sound, network, Bluetooth, battery...).
# Each entry is "command:arch-package".
need=(niri:niri cargo:rust git:git cc:base-devel pkg-config:pkgconf)
want=(
    pactl:pipewire-pulse wpctl:wireplumber nmcli:networkmanager nm-connection-editor:network-manager-applet
    bluetoothctl:bluez-utils upower:upower playerctl:playerctl
    fd:fd notify-send:libnotify xdg-open:xdg-utils curl:curl alacritty:alacritty
)
# The COSMIC apps: System76's file manager, editor, terminal and so on, which suit Tern well.
# Only the apps: not the COSMIC desktop (its panel, compositor or session), and not
# cosmic-screenshot, which brings COSMIC's desktop portal along.
cosmic_apps=(cosmic-files cosmic-text-editor cosmic-terminal cosmic-player cosmic-viewer cosmic-monitor cosmic-store)
cosmic=0
echo "Tern can install the COSMIC apps alongside it: Files, Text Editor, Terminal, Media Player,"
echo "Image Viewer, System Monitor and Store (from System76). Only the apps, not the COSMIC desktop."
if [ -n "${TERN_COSMIC:-}" ]; then
    cosmic="$TERN_COSMIC"
elif ask "Install the COSMIC apps?"; then
    cosmic=1
fi
if [ "$cosmic" = 1 ]; then
    # COSMIC Terminal stands in for Alacritty, Tern's terminal otherwise
    want=("${want[@]/alacritty:alacritty/}")
fi
echo

missing_need=()
missing_want=()
for e in "${need[@]}"; do have "${e%%:*}" || missing_need+=("$e"); done
for e in "${want[@]}"; do [ -n "$e" ] && ! have "${e%%:*}" && missing_want+=("$e"); done
missing_cosmic=()
if [ "$cosmic" = 1 ]; then
    for p in "${cosmic_apps[@]}"; do
        if have pacman; then pacman -Q "$p" >/dev/null 2>&1 || missing_cosmic+=("$p"); else missing_cosmic+=("$p"); fi
    done
fi

if [ ${#missing_need[@]} -gt 0 ] || [ ${#missing_want[@]} -gt 0 ] || [ ${#missing_cosmic[@]} -gt 0 ]; then
    [ ${#missing_need[@]} -gt 0 ] && say "Needed and not found: ${missing_need[*]%%:*}"
    [ ${#missing_want[@]} -gt 0 ] && say "Recommended and not found: ${missing_want[*]%%:*}"
    if have pacman; then
        pkgs=()
        for e in "${missing_need[@]}" "${missing_want[@]}"; do pkgs+=("${e#*:}"); done
        pkgs+=("${missing_cosmic[@]}")
        if ask "Install them with pacman (sudo pacman -S --needed ${pkgs[*]})?"; then
            sudo pacman -S --needed "${pkgs[@]}"
        fi
    else
        warn "Install them with your package manager. On Debian/Ubuntu the build also needs:"
        warn "    libpam0g-dev libxkbcommon-dev libwayland-dev libfontconfig-dev pkg-config build-essential"
        warn "Rust comes from https://rustup.rs if your distribution's is old."
        [ ${#missing_cosmic[@]} -gt 0 ] && warn "The COSMIC apps (${missing_cosmic[*]}) come from your distribution's repositories, where it has them."
    fi
fi
# rustup installs cargo outside PATH until a new shell starts
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"
for e in "${need[@]}"; do
    have "${e%%:*}" || die "Still missing ${e%%:*}: install it and run this again."
done
ok "$(niri --version 2>/dev/null | head -1), $(cargo --version)"

# --- the code -------------------------------------------------------------------------------
# Run from a copy of the code: use it. Piped from curl: fetch (or update) it in TERN_DIR.
here="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd || true)"
if [ -n "$here" ] && [ -x "$here/bin/tern" ] && [ -f "$here/Cargo.toml" ]; then
    src="$here"
    ok "Using the code in $src"
elif [ -d "$TERN_DIR/.git" ]; then
    src="$TERN_DIR"
    say "Updating the code in $src"
    git -C "$src" pull --ff-only
else
    src="$TERN_DIR"
    say "Downloading Tern to $src"
    mkdir -p "$(dirname "$src")"
    git clone --depth 1 "$REPO_URL" "$src"
fi

# --- build and install ----------------------------------------------------------------------
say "Building and installing (the first build takes a few minutes)"
"$src/bin/tern" update --force

# The login screen entry, and tern-session where login screens look for programs (they
# usually don't search ~/.local/bin).
session_file=/usr/share/wayland-sessions/tern.desktop
portal_file=/usr/share/xdg-desktop-portal/portals/tern.portal
if ! cmp -s "$src/session/tern.desktop" "$session_file" 2>/dev/null || [ ! -e /usr/local/bin/tern-session ] || ! cmp -s "$src/session/tern.portal" "$portal_file" 2>/dev/null; then
    say "Adding Tern to the login screen, and its permission prompts for apps (needs your password):"
    echo "    sudo install -Dm644 $src/session/tern.desktop $session_file"
    echo "    sudo ln -sf $HOME/.local/bin/tern-session /usr/local/bin/tern-session"
    echo "    sudo install -Dm644 $src/session/tern.portal $portal_file"
    if ask "Go ahead?"; then
        sudo install -Dm644 "$src/session/tern.desktop" "$session_file"
        sudo ln -sf "$HOME/.local/bin/tern-session" /usr/local/bin/tern-session
        sudo install -Dm644 "$src/session/tern.portal" "$portal_file"
        "$HOME/.local/bin/tern-settings" --privacy-prompts on || true
        ok "Tern is on the login screen"
    else
        warn "Skipped: run those commands yourself to log in to Tern."
    fi
fi

# --- the COSMIC apps as your defaults --------------------------------------------------------
# The desktop entry each package installs (looked up, as the names vary).
desktop_of() { pacman -Qlq "$1" 2>/dev/null | grep -m1 '/applications/[^/]*\.desktop$' | xargs -r basename; }
if [ "$cosmic" = 1 ] && have pacman && have xdg-mime && ask "Make the COSMIC apps your default apps (files, text, images, video, music)?"; then
    set_default() {
        local app
        app=$(desktop_of "$1")
        [ -n "$app" ] || return 0
        shift
        xdg-mime default "$app" "$@" && ok "$app opens $*"
    }
    set_default cosmic-files inode/directory
    set_default cosmic-text-editor text/plain text/markdown application/x-shellscript
    set_default cosmic-viewer image/png image/jpeg image/webp image/gif image/avif
    set_default cosmic-player video/mp4 video/x-matroska video/webm audio/mpeg audio/flac audio/ogg
    # Tern's terminal (tern-terminal, Tern Settings > Apps), unless you've chosen one
    terms="${XDG_CONFIG_HOME:-$HOME/.config}/xdg-terminals.list"
    term=$(desktop_of cosmic-terminal)
    if [ -n "$term" ] && ! grep -qv -e '^#' -e '^[[:space:]]*$' "$terms" 2>/dev/null; then
        echo "$term" >"$terms"
        ok "$term is your terminal"
    fi
fi

case ":$PATH:" in
*":$HOME/.local/bin:"*) ;;
*) warn "$HOME/.local/bin isn't on your PATH, so the 'tern' command won't be found in a terminal. Add it in your shell's profile." ;;
esac

echo
bold "Tern is installed."
echo "  • Log out, pick \"Tern\" on the login screen, and log in."
echo "  • Super+Tab or tap Super for the overview, Super+Space to search, Super+, for Tern Settings."
echo "  • Update later with:  tern update   (or run this installer again)"
