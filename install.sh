#!/usr/bin/env bash
# Install Tern Desktop.
#
#   curl -fsSL https://raw.githubusercontent.com/alastairtech/tern/main/install.sh | bash
#
# or, from a copy of the code:  ./install.sh
#
# Builds Tern from source and installs it for you, in ~/.local. On a minimal Arch install it
# also offers what's missing system-wide: packages, graphics drivers, a login screen (GDM),
# the network and Bluetooth services, and a firewall. Each asks first. Run it again any time
# to update.
# Environment: TERN_DIR (where the code goes, default ~/.local/share/tern/src),
# TERN_YES=1 (answer yes to every question), TERN_COSMIC=1 or 0 (the COSMIC apps question),
# TERN_GDM=1 or 0 (the GDM question, asked only when no login screen is set up),
# TERN_FIREWALL=1 or 0 (the firewalld question, asked only when no firewall is on),
# TERN_USER (run as root: the account to install Tern for, made if it doesn't exist).
set -euo pipefail

REPO_URL="https://github.com/alastairtech/tern.git"
SCRIPT_URL="https://raw.githubusercontent.com/alastairtech/tern/main/install.sh"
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

[ "$(uname -s)" = Linux ] || die "Tern runs on Linux."
have systemctl || die "Tern needs systemd (it runs as a systemd user session)."
[ ! -d /run/archiso ] || die "This is the Arch install USB (archiso), not an installed system: anything installed here
   is gone at the next boot. Install Arch to the disk first (archinstall, Minimal profile), reboot into
   it, log in, then run this again."

# --- run as root: an account to install for -------------------------------------------------
# Tern is installed for a user (in ~/.local, as a systemd user session), not for root. On a
# fresh minimal Arch install root is often the only account and there's no sudo, so make the
# account (or use one that exists), give it sudo, and carry on as it. machinectl gives it a
# real login session, which `tern update` needs (su and runuser don't start its user services).
if [ "$(id -u)" -eq 0 ]; then
    have pacman || die "Run this as yourself, not as root (it asks for your password when it needs to)."
    say "Tern is installed for a user account, not for root."
    name="${TERN_USER:-}"
    if [ -z "$name" ]; then
        [ -r /dev/tty ] || die "Set TERN_USER to the account to install Tern for, or run this from a terminal."
        accounts=$(awk -F: '$3 >= 1000 && $3 < 60000 && $7 !~ /(nologin|false)$/ {print $1}' /etc/passwd | xargs)
        if [ -n "$accounts" ]; then
            echo "    Accounts on this computer: $accounts"
            read -r -p "Install Tern for which account (a new name makes a new account)? " name </dev/tty
        else
            read -r -p "Name for your new account (lowercase, e.g. alex): " name </dev/tty
        fi
    fi
    [[ "$name" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] || die "'$name' isn't a valid account name (lowercase letters, digits, - and _)."
    [ "$name" != root ] || die "Pick an account other than root."

    steps=()
    set_password=0
    if ! id "$name" >/dev/null 2>&1; then
        steps+=("useradd -m -G wheel -s /bin/bash $name")
        set_password=1
    elif [ "$(passwd -S "$name" 2>/dev/null | awk '{print $2}')" != P ]; then
        set_password=1 # an account with no usable password can't log in or use sudo
    fi
    [ "$set_password" = 0 ] || steps+=("passwd $name")
    have sudo || steps+=("pacman -S --needed sudo")
    id -nG "$name" 2>/dev/null | grep -qw wheel || steps+=("usermod -aG wheel $name")
    wheel_rule=/etc/sudoers.d/10-wheel
    grep -Eqs '^[[:space:]]*%wheel[[:space:]]+ALL' /etc/sudoers /etc/sudoers.d/* ||
        steps+=("echo '%wheel ALL=(ALL:ALL) ALL' > $wheel_rule   (lets wheel use sudo)")
    if [ ${#steps[@]} -gt 0 ]; then
        say "Setting up $name:"
        printf '    %s\n' "${steps[@]}"
        ask "Go ahead?" || die "Stopped: log in as a user with sudo and run this again."
        id "$name" >/dev/null 2>&1 || useradd -m -G wheel -s /bin/bash "$name"
        if [ "$set_password" = 1 ]; then
            echo "Choose a password for $name (you'll log in with it, and sudo asks for it):"
            tries=0
            until passwd "$name" </dev/tty; do
                tries=$((tries + 1))
                [ "$tries" -lt 3 ] || die "No password set: run 'passwd $name', then run this again."
                warn "Try again."
            done
        fi
        have sudo || pacman -S --needed --noconfirm sudo
        usermod -aG wheel "$name"
        if ! grep -Eqs '^[[:space:]]*%wheel[[:space:]]+ALL' /etc/sudoers /etc/sudoers.d/*; then
            tmp=$(mktemp)
            echo '%wheel ALL=(ALL:ALL) ALL' >"$tmp"
            visudo -cqf "$tmp" || die "Couldn't write a valid sudo rule for wheel."
            install -Dm440 "$tmp" "$wheel_rule"
            rm -f "$tmp"
        fi
        ok "$name is ready, with sudo"
    fi

    # Carry on as the account, with a copy of this script it can read (/root is private).
    script=$(mktemp /tmp/tern-install.XXXXXX)
    if [ -f "${BASH_SOURCE[0]:-}" ]; then
        cp "${BASH_SOURCE[0]}" "$script"
    else
        curl -fsSL "$SCRIPT_URL" -o "$script"
    fi
    chmod 755 "$script"
    pass=()
    for v in TERN_YES TERN_COSMIC TERN_GDM TERN_FIREWALL; do
        if [ -n "${!v:-}" ]; then pass+=(-E "$v=${!v}"); fi
    done
    say "Continuing as $name (sudo will ask for $name's password)"
    status=0
    # Its keyboard input is the terminal: through `curl | bash`, stdin is the script download.
    machinectl shell "${pass[@]}" "$name@.host" /bin/bash "$script" </dev/tty || status=$?
    rm -f "$script"
    if [ "$status" -ne 0 ]; then
        warn "Couldn't finish as $name. Log in as $name and run:"
        warn "    curl -fsSL $SCRIPT_URL | bash"
    fi
    exit "$status"
fi

have sudo || die "This installer needs sudo. Run it as root once, and it sets up an account with sudo for you."

# Set later: whether a reboot is needed to finish (new graphics driver, login screen, services).
reboot=0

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

# --- graphics drivers -----------------------------------------------------------------------
# A minimal Arch install has no graphics drivers, so niri (and the login screen) have nothing
# to draw with. Find the graphics cards in /sys (no lspci on a minimal install) and offer what
# each needs. NVIDIA: Arch's driver (nvidia-open) covers RTX 20 / GTX 16 series and newer
# (device IDs from 0x1e00); older cards get the open nouveau driver in Mesa.
gpus() {
    local d
    for d in /sys/bus/pci/devices/*; do
        case "$(cat "$d/class" 2>/dev/null)" in
        0x03*) echo "$(cat "$d/vendor") $(cat "$d/device")" ;;
        esac
    done
}
if have pacman; then
    gpu_pkgs=()
    gpu_units=()
    nvidia=0
    nvidia_old=0
    while read -r vendor device; do
        case "$vendor" in
        0x8086) gpu_pkgs+=(mesa vulkan-intel intel-media-driver) ;;
        0x1002) gpu_pkgs+=(mesa vulkan-radeon) ;;
        0x10de)
            if ((device >= 0x1e00)); then
                nvidia=1
            else
                nvidia_old=1
                gpu_pkgs+=(mesa vulkan-nouveau)
            fi
            ;;
        *) gpu_pkgs+=(mesa) ;; # virtual machines and the rest
        esac
    done < <(gpus)
    if [ "$nvidia" = 1 ]; then
        if ! have nvidia-smi; then
            # The prebuilt module only fits the stock kernel; any other kernel needs DKMS and headers.
            kernels=$(pacman -Qq linux linux-lts linux-zen linux-hardened 2>/dev/null || true)
            if [ "$kernels" = linux ]; then
                gpu_pkgs+=(nvidia-open nvidia-utils)
            else
                gpu_pkgs+=(nvidia-open-dkms nvidia-utils)
                for k in $kernels; do gpu_pkgs+=("$k-headers"); done
            fi
        fi
        # Arch's driver keeps video memory across sleep, which needs these (GDM also hides
        # Wayland sessions, Tern included, without them).
        for u in nvidia-suspend nvidia-hibernate nvidia-resume; do
            systemctl is-enabled -q "$u.service" 2>/dev/null || gpu_units+=("$u.service")
        done
    fi
    missing_gpu=()
    for p in $(printf '%s\n' "${gpu_pkgs[@]}" | sort -u); do
        pacman -Q "$p" >/dev/null 2>&1 || missing_gpu+=("$p")
    done
    if [ ${#missing_gpu[@]} -gt 0 ] || [ ${#gpu_units[@]} -gt 0 ]; then
        say "Graphics drivers for this computer:"
        [ ${#missing_gpu[@]} -gt 0 ] && echo "    sudo pacman -S --needed ${missing_gpu[*]}"
        [ ${#gpu_units[@]} -gt 0 ] && echo "    sudo systemctl enable ${gpu_units[*]}"
        if ask "Install them?"; then
            [ ${#missing_gpu[@]} -gt 0 ] && sudo pacman -S --needed "${missing_gpu[@]}"
            [ ${#gpu_units[@]} -gt 0 ] && sudo systemctl enable "${gpu_units[@]}"
            ok "Graphics drivers installed"
            reboot=1
        else
            warn "Skipped: without graphics drivers, Tern may not start."
        fi
    elif [ -n "$(gpus)" ]; then
        ok "Graphics drivers"
    fi
    if [ "$nvidia_old" = 1 ]; then
        warn "This NVIDIA card (GTX 10 series or older) isn't supported by Arch's NVIDIA driver, so it"
        warn "uses the open nouveau driver. For NVIDIA's own, install nvidia-580xx-dkms from the AUR."
    fi
fi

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

# --- a login screen --------------------------------------------------------------------------
# A minimal install has no login screen (display manager), so offer GDM: it lists Tern from the
# session file above, and offers fingerprint login alongside the password (through fprintd).
# A login screen that's already set up is left alone.
dm_link=/etc/systemd/system/display-manager.service
gdm=0
if [ -e "$dm_link" ]; then
    ok "Login screen: $(basename "$(readlink -f "$dm_link")" .service)"
elif have pacman; then
    say "No login screen (display manager) is set up, so you'd only get a text console at boot."
    echo "    sudo pacman -S --needed gdm fprintd"
    echo "    sudo systemctl enable gdm.service"
    if [ -n "${TERN_GDM:-}" ]; then
        gdm="$TERN_GDM"
    elif ask "Install GDM as the login screen (with fprintd, for fingerprint login)?"; then
        gdm=1
    fi
    if [ "$gdm" = 1 ]; then
        sudo pacman -S --needed gdm fprintd
        sudo systemctl enable gdm.service
        ok "GDM is the login screen from the next boot"
        reboot=1
    else
        warn "Skipped: without a login screen, start Tern from the console with:  tern-session"
    fi
else
    warn "No login screen (display manager) is set up. Install and enable one (GDM, SDDM, greetd...)"
    warn "to log in to Tern, or start it from the console with:  tern-session"
fi

# --- network and Bluetooth --------------------------------------------------------------------
# The bar's network and Bluetooth menus need NetworkManager and bluetoothd running, which
# installing them doesn't do. Other network tools (often set up by a minimal install) would
# fight NetworkManager over the connection, so they're turned off, from the next boot only, so
# the connection this installer is using stays up.
if have systemctl; then
    enable_units=()
    disable_units=()
    if have nmcli && ! systemctl is-enabled -q NetworkManager.service 2>/dev/null; then
        enable_units+=(NetworkManager.service)
        for u in systemd-networkd.service iwd.service dhcpcd.service; do
            systemctl is-enabled -q "$u" 2>/dev/null && disable_units+=("$u")
        done
    fi
    if have bluetoothctl && [ -n "$(ls -A /sys/class/bluetooth 2>/dev/null)" ] &&
        ! systemctl is-enabled -q bluetooth.service 2>/dev/null; then
        enable_units+=(bluetooth.service)
    fi
    if [ ${#enable_units[@]} -gt 0 ]; then
        say "Turning on at startup what the bar's network and Bluetooth menus use:"
        echo "    sudo systemctl enable ${enable_units[*]}"
        if [ ${#disable_units[@]} -gt 0 ]; then
            echo "    sudo systemctl disable ${disable_units[*]}"
            echo "  (${disable_units[*]%.service} would fight NetworkManager over the connection. You'll"
            echo "  join Wi-Fi again from the bar after the reboot; wired connections just work.)"
        fi
        if ask "Go ahead?"; then
            sudo systemctl enable "${enable_units[@]}"
            if [ ${#disable_units[@]} -gt 0 ]; then sudo systemctl disable "${disable_units[@]}"; fi
            ok "${enable_units[*]%.service} start with the computer"
            reboot=1
        else
            warn "Skipped: the bar's network and Bluetooth menus won't work until they're running."
        fi
    fi
fi

# --- a firewall -----------------------------------------------------------------------------
# A minimal install doesn't filter incoming connections. firewalld works with NetworkManager:
# each connection gets a zone, and the default (public) lets in replies and DHCP but blocks new
# incoming connections. A firewall that's already on is left alone. Like the services above, it
# starts from the next boot, so it can't cut off the connection this installer is using.
fw_on=""
for u in firewalld ufw nftables iptables ip6tables; do
    if systemctl is-enabled -q "$u.service" 2>/dev/null; then
        fw_on="$u"
        break
    fi
done
if [ -n "$fw_on" ]; then
    ok "Firewall: $fw_on"
elif have pacman; then
    say "No firewall is turned on, so nothing blocks incoming connections."
    pacman -Q firewalld >/dev/null 2>&1 || echo "    sudo pacman -S --needed firewalld"
    echo "    sudo systemctl enable firewalld.service"
    firewall=0
    if [ -n "${TERN_FIREWALL:-}" ]; then
        firewall="$TERN_FIREWALL"
    elif ask "Turn on firewalld?"; then
        firewall=1
    fi
    if [ "$firewall" = 1 ]; then
        pacman -Q firewalld >/dev/null 2>&1 || sudo pacman -S --needed firewalld
        sudo systemctl enable firewalld.service
        ok "firewalld starts with the computer"
        reboot=1
    else
        warn "Skipped: no firewall."
    fi
else
    warn "No firewall is turned on. Your distribution's firewall (firewalld, ufw...) is worth enabling."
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
if [ "$gdm" = 1 ]; then
    echo "  • For fingerprint login, enroll a finger first with:  fprintd-enroll"
    echo "  • Reboot, choose \"Tern\" from the gear button on the login screen, and log in."
elif [ "$reboot" = 1 ]; then
    echo "  • Reboot, pick \"Tern\" on the login screen, and log in."
else
    echo "  • Log out, pick \"Tern\" on the login screen, and log in."
fi
echo "  • Super+Tab or tap Super for the overview, Super+Space to search, Super+, for Tern Settings."
echo "  • Update later with:  tern update   (or run this installer again)"
