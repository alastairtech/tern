#!/usr/bin/env bash
# Install Tern Desktop.
#
#   curl -fsSL https://raw.githubusercontent.com/alastairtech/tern/main/install.sh | bash
#
# or, from a copy of the code:  ./install.sh
#
# Options (through curl: ... | bash -s -- --reinstall):
#   --reinstall   delete Tern's code, build and settings (not the niri it built), then install it fresh
#   --uninstall   remove Tern (not the packages, drivers or login screen it set up)
#
# Booted from the Arch install USB (as root), it installs Arch on a disk first (erasing it, after
# asking), then Tern in the new system. Otherwise:
# builds Tern from source and installs it for you, in ~/.local. On a minimal Arch install it
# also offers what's missing system-wide: packages, graphics drivers, a login screen (ReGreet),
# the network and Bluetooth services, and a firewall. Each asks first. Run it again any time
# to update.
# Environment: TERN_DIR (where the code goes, default ~/.local/share/tern/src),
# TERN_YES=1 (answer yes to every question), TERN_COSMIC=1 or 0 (the COSMIC apps question),
# TERN_GREETER=1 or 0 (the login screen question, asked only when none is set up),
# TERN_FIREWALL=1 or 0 (the firewalld question, asked only when no firewall is on),
# TERN_NIRI=1 or 0 (building the latest niri, for live window previews),
# TERN_USER (run as root: the account to install Tern for, made if it doesn't exist),
# TERN_REINSTALL=1 and TERN_UNINSTALL=1 (the same as the options).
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
# Install packages with pacman; TERN_YES=1 also answers pacman's own "Proceed?".
pacman_s() {
    local yes=()
    [ "${TERN_YES:-0}" = 1 ] && yes=(--noconfirm)
    sudo pacman -S --needed "${yes[@]}" "$@"
}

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

for arg in "$@"; do
    case "$arg" in
    --reinstall) TERN_REINSTALL=1 ;;
    --uninstall) TERN_UNINSTALL=1 ;;
    -h | --help)
        echo "Install Tern Desktop. Options: --reinstall (delete Tern's code, build and settings, then"
        echo "install it fresh), --uninstall (remove Tern). Through curl: ... | bash -s -- --reinstall"
        exit 0
        ;;
    *) die "Unknown option: $arg (use --reinstall or --uninstall)" ;;
    esac
done
reinstall="${TERN_REINSTALL:-0}"
uninstall="${TERN_UNINSTALL:-0}"
[ "$reinstall" != 1 ] || [ "$uninstall" != 1 ] || die "Use --reinstall or --uninstall, not both."

bold "Tern Desktop installer"
echo

[ "$(uname -s)" = Linux ] || die "Tern runs on Linux."
have systemctl || die "Tern needs systemd (it runs as a systemd user session)."

# --- fresh install from the Arch USB --------------------------------------------------------
# Booted from the Arch install USB (archiso): put Arch on a disk, then Tern in it, in one run.
# Every question comes first; after the last (typing the disk's name to erase it) it runs on
# its own. UEFI only (systemd-boot), a whole disk, ext4, and LUKS encryption if you want it.
# Only as root: the USB has no other account, so a non-root run that sees /run/archiso is this
# script's second run, inside the new system for Tern's part (arch-chroot shares the USB's /run).
# TERN_IN_NEW_SYSTEM marks that run too.
if [ -d /run/archiso ] && [ "$(id -u)" -eq 0 ] && [ "${TERN_IN_NEW_SYSTEM:-0}" != 1 ]; then
    [ "$uninstall" != 1 ] || die "This is the Arch install USB: there's no Tern here to uninstall."
    [ -d /sys/firmware/efi/efivars ] || die "This computer started the USB in legacy BIOS mode, and Tern's installer needs UEFI.
   Turn off CSM / legacy boot in the firmware settings, then boot the USB again."
    [ -r /dev/tty ] || die "Run this from the computer's console, so it can ask questions."
    curl -fsI --max-time 10 https://archlinux.org >/dev/null ||
        die "No internet connection. For Wi-Fi run 'iwctl', then: station wlan0 connect YOUR-NETWORK"
    timedatectl set-ntp true 2>/dev/null || true

    # prompt VAR "question" [default]
    prompt() {
        local ans
        read -r -p "$2${3:+ [$3]}: " ans </dev/tty
        printf -v "$1" '%s' "${ans:-${3:-}}"
    }
    # secret VAR "question": asked twice, not shown
    secret() {
        local a b
        while :; do
            read -rs -p "$2: " a </dev/tty
            echo
            read -rs -p "Again, to check: " b </dev/tty
            echo
            [ -n "$a" ] && [ "$a" = "$b" ] && break
            warn "They didn't match, or were empty. Try again."
        done
        printf -v "$1" '%s' "$a"
    }

    bold "Install Arch Linux and Tern on this computer"
    echo "This erases a whole disk. Answer a few questions; nothing is changed until the last one."
    echo

    # The disk. Not the USB this is running from, and not RAM disks or CD drives.
    boot_src=$(findmnt -no SOURCE /run/archiso/bootmnt 2>/dev/null || true)
    boot_disk=""
    [ -n "$boot_src" ] && boot_disk=$(lsblk -no PKNAME "$boot_src" 2>/dev/null | head -1)
    mapfile -t disks < <(lsblk -dpno NAME,TYPE,RO | awk '$2 == "disk" && $3 == 0 {print $1}' |
        grep -Ev '^/dev/(zram|loop|sr)' | grep -vx "/dev/${boot_disk:-none}" || true)
    [ ${#disks[@]} -gt 0 ] || die "No disk to install to was found."
    say "Disks:"
    for i in "${!disks[@]}"; do
        printf '    %d) %s  %s  %s\n' $((i + 1)) "${disks[$i]}" \
            "$(lsblk -dno SIZE "${disks[$i]}" | xargs)" "$(lsblk -dno MODEL "${disks[$i]}" | xargs)"
    done
    while :; do
        prompt n "Install to which disk (number)" "$([ ${#disks[@]} -eq 1 ] && echo 1)"
        [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le ${#disks[@]} ] && break
        warn "Type one of the numbers above."
    done
    disk="${disks[$((n - 1))]}"
    [ "$(lsblk -bdno SIZE "$disk")" -ge $((20 * 1024 ** 3)) ] || die "$disk is too small: Arch and Tern need at least 20 GB."

    encrypt=0
    if ask "Encrypt the disk? (You'll type a passphrase every time the computer starts.)"; then
        encrypt=1
        secret luks_pass "Disk passphrase"
    fi

    while :; do
        prompt name "Your account name (lowercase, e.g. alex)"
        [[ "$name" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] && [ "$name" != root ] && break
        warn "Use lowercase letters, digits, - and _ (and not 'root')."
    done
    secret user_pass "Password for $name (for logging in and sudo)"

    prompt host "Computer name" "tern"
    tz_guess=$(curl -fs --max-time 5 https://ipapi.co/timezone 2>/dev/null || true)
    [ -f "/usr/share/zoneinfo/$tz_guess" ] || tz_guess=UTC
    while :; do
        prompt tz "Time zone" "$tz_guess"
        [ -f "/usr/share/zoneinfo/$tz" ] && break
        warn "Not a time zone. Examples: Australia/Melbourne, Europe/London, America/New_York."
    done
    case "$tz" in
    Australia/*) locale_guess=en_AU.UTF-8 ;;
    Europe/London) locale_guess=en_GB.UTF-8 ;;
    Pacific/Auckland) locale_guess=en_NZ.UTF-8 ;;
    America/Toronto | America/Vancouver) locale_guess=en_CA.UTF-8 ;;
    *) locale_guess=en_US.UTF-8 ;;
    esac
    while :; do
        prompt locale "Language and formats" "$locale_guess"
        grep -q "^$locale " /usr/share/i18n/SUPPORTED 2>/dev/null && break
        warn "Not a locale. Examples: en_AU.UTF-8, en_US.UTF-8, de_DE.UTF-8."
    done
    while :; do
        prompt keymap "Keyboard layout for the console and disk passphrase" "us"
        localectl list-keymaps 2>/dev/null | grep -qx "$keymap" && break
        warn "Not a keyboard layout. Examples: us, uk, de."
    done
    echo "Tern can install the COSMIC apps alongside it: Files, Text Editor, Terminal, Media Player,"
    echo "Image Viewer and System Monitor (from System76). Only the apps, not the COSMIC desktop."
    cosmic=0
    ask "Install the COSMIC apps?" && cosmic=1

    echo
    say "Ready to install:"
    echo "    Disk:       $disk ($(lsblk -dno SIZE,MODEL "$disk" | xargs)), ERASED, ext4$([ "$encrypt" = 1 ] && echo ', encrypted')"
    echo "    Account:    $name (with sudo; root's password is locked)"
    echo "    Computer:   $host, $tz, $locale, keyboard $keymap"
    echo "    Then:       Tern, graphics drivers, ReGreet login screen (with fingerprint login),"
    echo "                the latest niri, NetworkManager, Bluetooth, firewalld, Flatpak with Flathub,"
    echo "                the Bazaar app store$([ "$cosmic" = 1 ] && echo ', the COSMIC apps')"
    echo
    prompt confirm "Everything on $disk will be erased. Type $disk to go ahead"
    [ "$confirm" = "$disk" ] || die "Stopped: nothing was changed."

    trap 'warn "The install stopped (line $LINENO) and the disk is half set up. Run this again to start over."' ERR

    # Partitions: a 1 GiB EFI system partition (the kernels live there, for systemd-boot) and
    # the rest for Arch.
    say "Partitioning $disk"
    umount -R /mnt 2>/dev/null || true
    [ -e /dev/mapper/root ] && cryptsetup close root
    # Let go of whatever is still using the disk (the USB may have turned on swap, LVM volumes,
    # RAID arrays or encrypted volumes it found there): the innermost first, then the disk is free.
    have vgchange && vgchange -an >/dev/null 2>&1 || true
    lsblk -lnpo NAME,TYPE "$disk" | tail -n +2 | tac | while read -r dev type; do
        swapoff "$dev" 2>/dev/null || true
        umount -qA "$dev" 2>/dev/null || true
        case "$type" in
        crypt) cryptsetup close "$dev" 2>/dev/null || true ;;
        lvm) dmsetup remove "$dev" 2>/dev/null || true ;;
        raid*) mdadm --stop "$dev" >/dev/null 2>&1 || true ;;
        esac
    done
    wipefs -af "$disk" >/dev/null
    sfdisk -q --wipe always "$disk" <<'EOF'
label: gpt
size=1GiB, type=uefi, name="EFI"
type=linux, name="root"
EOF
    case "$disk" in
    *[0-9]) esp="${disk}p1" root_part="${disk}p2" ;;
    *) esp="${disk}1" root_part="${disk}2" ;;
    esac
    # The kernel and udev can take a moment to show the new partitions.
    partprobe "$disk" 2>/dev/null || true
    udevadm settle
    for _ in $(seq 20); do
        [ -b "$esp" ] && [ -b "$root_part" ] && break
        sleep 0.5
    done
    [ -b "$esp" ] && [ -b "$root_part" ] || die "The new partitions on $disk didn't appear. Restart the USB and run this again."
    root_dev="$root_part"
    if [ "$encrypt" = 1 ]; then
        say "Encrypting $root_part"
        printf '%s' "$luks_pass" | cryptsetup luksFormat --type luks2 --batch-mode --key-file=- "$root_part"
        printf '%s' "$luks_pass" | cryptsetup open --key-file=- "$root_part" root
        root_dev=/dev/mapper/root
    fi
    mkfs.fat -F 32 -n EFI "$esp" >/dev/null
    mkfs.ext4 -F -q -L root "$root_dev"
    mount "$root_dev" /mnt
    mount --mkdir -o fmask=0077,dmask=0077 "$esp" /mnt/boot

    # Arch itself. The rest (niri, drivers, login screen...) comes from Tern's part below.
    say "Installing Arch"
    ucode=""
    grep -q GenuineIntel /proc/cpuinfo && ucode=intel-ucode
    grep -q AuthenticAMD /proc/cpuinfo && ucode=amd-ucode
    base_pkgs=(base linux linux-firmware sof-firmware cryptsetup sudo networkmanager git curl nano man-db)
    [ -n "$ucode" ] && base_pkgs+=("$ucode")
    pacstrap -K /mnt "${base_pkgs[@]}"
    genfstab -U /mnt >>/mnt/etc/fstab

    say "Setting up the system"
    ln -sf "/usr/share/zoneinfo/$tz" /mnt/etc/localtime
    arch-chroot /mnt hwclock --systohc
    sed -i "s/^#\\($locale \\)/\\1/" /mnt/etc/locale.gen
    arch-chroot /mnt locale-gen >/dev/null
    echo "LANG=$locale" >/mnt/etc/locale.conf
    echo "KEYMAP=$keymap" >/mnt/etc/vconsole.conf
    echo "$host" >/mnt/etc/hostname

    # Unlocking the disk at startup: the initramfs's own hooks (systemd-based or busybox-based,
    # whichever this mkinitcpio defaults to) and the matching kernel options.
    hooks=$(grep -E '^HOOKS=' /mnt/etc/mkinitcpio.conf)
    if [ "$encrypt" = 1 ]; then
        luks_uuid=$(blkid -s UUID -o value "$root_part")
        if grep -qw systemd <<<"$hooks"; then
            enc_hook=sd-encrypt
            root_opts="rd.luks.name=$luks_uuid=root root=/dev/mapper/root rw"
        else
            enc_hook=encrypt
            root_opts="cryptdevice=UUID=$luks_uuid:root root=/dev/mapper/root rw"
        fi
        sed -i -E "/^HOOKS=/ s/\\bfilesystems\\b/$enc_hook filesystems/" /mnt/etc/mkinitcpio.conf
        arch-chroot /mnt mkinitcpio -P
    else
        root_opts="root=UUID=$(blkid -s UUID -o value "$root_dev") rw"
    fi

    # systemd-boot. Microcode goes in the initramfs when mkinitcpio has the microcode hook,
    # otherwise it's loaded first, from its own file.
    arch-chroot /mnt bootctl install >/dev/null
    ucode_line=""
    [ -n "$ucode" ] && ! grep -qw microcode <<<"$hooks" && ucode_line="initrd  /$ucode.img"
    printf 'default arch.conf\ntimeout 3\neditor no\n' >/mnt/boot/loader/loader.conf
    for kind in "" -fallback; do
        {
            echo "title   Arch Linux${kind:+ (fallback)}"
            echo "linux   /vmlinuz-linux"
            [ -n "$ucode_line" ] && echo "$ucode_line"
            echo "initrd  /initramfs-linux$kind.img"
            echo "options $root_opts"
        } >"/mnt/boot/loader/entries/arch$kind.conf"
    done
    arch-chroot /mnt systemctl enable --quiet systemd-boot-update.service NetworkManager.service

    # The account, with sudo for wheel. root's password is locked: sudo is the way in.
    arch-chroot /mnt useradd -m -G wheel -s /bin/bash "$name"
    printf '%s:%s\n' "$name" "$user_pass" | arch-chroot /mnt chpasswd
    mkdir -p /mnt/etc/sudoers.d
    printf '%%wheel ALL=(ALL:ALL) ALL\n' >/mnt/etc/sudoers.d/10-wheel
    chmod 440 /mnt/etc/sudoers.d/10-wheel
    arch-chroot /mnt passwd -q -l root

    # Wi-Fi joined on the USB (with iwctl), so the new system connects by itself.
    for f in /var/lib/iwd/*.psk; do
        [ -f "$f" ] || continue
        ssid=$(basename "$f" .psk)
        pass=$(sed -n 's/^Passphrase=//p' "$f")
        case "$ssid" in =*) continue ;; esac # names iwd hex-encodes; join those from the bar
        [ -n "$pass" ] || continue
        install -Dm600 /dev/stdin "/mnt/etc/NetworkManager/system-connections/$ssid.nmconnection" <<EOF
[connection]
id=$ssid
type=wifi

[wifi]
mode=infrastructure
ssid=$ssid

[wifi-security]
key-mgmt=wpa-psk
psk=$pass

[ipv4]
method=auto

[ipv6]
method=auto
EOF
        ok "Wi-Fi network $ssid carried over"
    done

    # Tern, installed by this same script running as the new account inside the new system, with
    # every question answered yes and sudo without a password until it's done.
    say "Installing Tern for $name"
    # However this run ends (an error, Ctrl-C, the terminal closing), take the passwordless sudo
    # rule off the new system again: left there, it would let the account sudo without a password.
    nopasswd=/mnt/etc/sudoers.d/99-tern-install
    trap 'rm -f "$nopasswd" /mnt/var/tmp/tern-install.sh' EXIT
    trap 'exit 130' INT TERM HUP
    printf '%s ALL=(ALL) NOPASSWD: ALL\n' "$name" >"$nopasswd"
    chmod 440 "$nopasswd"
    if [ -f "${BASH_SOURCE[0]:-}" ]; then
        install -Dm755 "${BASH_SOURCE[0]}" /mnt/var/tmp/tern-install.sh
    else
        curl -fsSL "$SCRIPT_URL" -o /mnt/var/tmp/tern-install.sh
        chmod 755 /mnt/var/tmp/tern-install.sh
    fi
    status=0
    arch-chroot /mnt su - "$name" -c \
        "TERN_IN_NEW_SYSTEM=1 TERN_YES=1 TERN_COSMIC=$cosmic TERN_GREETER=1 TERN_FIREWALL=1 TERN_NIRI=1 bash /var/tmp/tern-install.sh" \
        </dev/tty || status=$?
    rm -f "$nopasswd" /mnt/var/tmp/tern-install.sh
    trap - ERR EXIT INT TERM HUP
    if [ "$status" -ne 0 ]; then
        warn "Arch is installed, but Tern's part stopped. Arch still starts (log in at the console as $name);"
        warn "then run:  curl -fsSL $SCRIPT_URL | bash"
    fi

    sync
    umount -R /mnt
    [ "$encrypt" = 1 ] && cryptsetup close root
    echo
    bold "Done. Remove the USB and restart."
    if [ "$encrypt" = 1 ]; then
        echo "  • Type the disk passphrase, then log in as $name on the login screen."
    else
        echo "  • Log in as $name on the login screen."
    fi
    echo "  • For fingerprint login, enroll a finger once you're in:  fprintd-enroll"
    ask "Restart now?" && systemctl reboot
    exit "$status"
fi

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
    [ "$uninstall" != 1 ] || id "$name" >/dev/null 2>&1 || die "There's no account called $name."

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
    TERN_REINSTALL="$reinstall" TERN_UNINSTALL="$uninstall"
    for v in TERN_YES TERN_COSMIC TERN_GREETER TERN_GDM TERN_FIREWALL TERN_NIRI TERN_REINSTALL TERN_UNINSTALL; do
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

# --- reinstall and uninstall ----------------------------------------------------------------
# What Tern puts in your home folder, and the three system files that put it on the login screen.
# Packages, drivers, the login screen and services the installer set up stay: other desktops
# may use them. COSMIC default apps and ~/.config/niri are yours and stay too.
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
conf_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
# (Tern's data folder and the niri it built are handled in remove_tern: a reinstall keeps niri.)
tern_files=(
    "$HOME/.local/bin/tern" "$HOME/.local/bin/tern-shell" "$HOME/.local/bin/tern-lock"
    "$HOME/.local/bin/tern-wallpaper" "$HOME/.local/bin/tern-settings" "$HOME/.local/bin/tern-terminal"
    "$HOME/.local/bin/tern-session"
    "$conf_dir/systemd/user/tern.service" "$conf_dir/systemd/user/tern-shell.service"
    "$conf_dir/systemd/user/tern-wallpaper.service" "$conf_dir/systemd/user/tern.service.wants"
    "$data_dir/applications/tern-settings.desktop"
)
# The PATH line this installer adds to your shell profile, below the marker.
path_marker="# Added by the Tern installer: its programs are in ~/.local/bin"
profiles=("$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.zprofile" "$HOME/.profile" "${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/tern-path.fish")
tern_system_files=(/usr/share/wayland-sessions/tern.desktop /usr/local/bin/tern-session
    /usr/share/xdg-desktop-portal/portals/tern.portal)
remove_tern() { # remove_tern KEEP_SETTINGS KEEP_NIRI
    systemctl --user disable --quiet tern-shell.service tern-wallpaper.service 2>/dev/null || true
    rm -rf "${tern_files[@]}"
    if [ "$2" = 1 ]; then
        # Everything in Tern's data folder but niri's code and build (about 10 minutes to redo),
        # and the niri built from it, which the installer then updates only when niri changed.
        if [ -d "$data_dir/tern" ]; then
            find "$data_dir/tern" -mindepth 1 -maxdepth 1 ! -name niri -exec rm -rf {} +
        fi
    else
        rm -rf "$data_dir/tern" "$HOME/.local/bin/niri-tern"
    fi
    rm -f "$data_dir"/icons/hicolor/*/apps/tern.png
    [ "$1" = 1 ] || rm -rf "$conf_dir/tern"
    systemctl --user daemon-reload 2>/dev/null || true
}
if [ "$uninstall" = 1 ]; then
    if systemctl --user -q is-active tern.service 2>/dev/null; then
        die "You're in the Tern session. Log in to another desktop (or a text console), then run this again."
    fi
    say "Removing Tern: its code and build, programs in ~/.local/bin, services and login screen entry."
    echo "    Packages, drivers, the login screen and the services it set up stay."
    ask "Uninstall Tern?" || die "Stopped: nothing was removed."
    keep=1
    ask "Remove your Tern settings too ($conf_dir/tern)?" && keep=0
    remove_tern "$keep" 0
    for f in "${profiles[@]}"; do
        if grep -qsF "$path_marker" "$f"; then sed -i "\\|^$path_marker\$|,+1d" "$f"; fi
    done
    present=()
    for f in "${tern_system_files[@]}"; do
        if [ -e "$f" ] || [ -L "$f" ]; then present+=("$f"); fi
    done
    if [ ${#present[@]} -gt 0 ]; then
        sudo rm -f "${present[@]}"
    fi
    ok "Tern is uninstalled$([ "$keep" = 1 ] && echo ". Your settings are still in $conf_dir/tern")."
    exit 0
fi
if [ "$reinstall" = 1 ]; then
    say "Reinstalling: Tern's code, build and settings ($conf_dir/tern) are deleted first (the niri it built stays)."
    ask "Go ahead?" || die "Stopped: nothing was changed."
    remove_tern 0 1
    ok "Old Tern removed; installing it fresh"
    echo
fi

# Set later: whether a reboot is needed to finish (new graphics driver, login screen, services).
reboot=0

# --- packages -------------------------------------------------------------------------------
# Needed: niri (the compositor), Rust (to build), git, and the libraries Tern builds against.
# Recommended: what the bar, menus and settings use (sound, network, Bluetooth, battery...).
# Each entry is "command:arch-package".
need=(niri:niri cargo:rust git:git cc:base-devel pkg-config:pkgconf)
want=(
    pactl:pipewire-pulse wpctl:wireplumber nmcli:networkmanager nm-connection-editor:network-manager-applet
    bluetoothctl:bluez-utils /usr/lib/bluetooth/bluetoothd:bluez upower:upower playerctl:playerctl
    fd:fd notify-send:libnotify xdg-open:xdg-utils curl:curl alacritty:alacritty flatpak:flatpak
)
# The COSMIC apps: System76's file manager, editor, terminal and so on, which suit Tern well.
# Only the apps: not the COSMIC desktop (its panel, compositor or session), and not
# cosmic-screenshot, which brings COSMIC's desktop portal along. Not COSMIC Store either: apps
# come from Flathub through Bazaar (below).
cosmic_apps=(cosmic-files cosmic-text-editor cosmic-terminal cosmic-player cosmic-viewer cosmic-monitor)
cosmic=0
echo "Tern can install the COSMIC apps alongside it: Files, Text Editor, Terminal, Media Player,"
echo "Image Viewer and System Monitor (from System76). Only the apps, not the COSMIC desktop."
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
            pacman_s "${pkgs[@]}"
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

# --- Flatpak, Flathub and Bazaar -------------------------------------------------------------
# Apps come from Flathub, system-wide (for every account), browsed and installed with Bazaar,
# a Flathub app store. Both are only added when missing, so a run to update changes nothing.
flathub_url="https://dl.flathub.org/repo/flathub.flatpakrepo"
bazaar_id="io.github.kolunmi.Bazaar"
if have flatpak; then
    if ! flatpak remotes --system --columns=name 2>/dev/null | grep -qx flathub; then
        say "Adding Flathub, where Flatpak apps come from"
        sudo flatpak remote-add --system --if-not-exists flathub "$flathub_url" ||
            warn "Couldn't add Flathub. Add it later with: sudo flatpak remote-add --if-not-exists flathub $flathub_url"
    fi
    if flatpak info --system "$bazaar_id" >/dev/null 2>&1; then
        ok "Flathub and Bazaar (the app store) are set up"
    else
        say "Installing Bazaar, an app store for Flathub (a few minutes the first time)"
        if sudo flatpak install --system --noninteractive -y flathub "$bazaar_id"; then
            ok "Bazaar installed: find it in the launcher after you log in to Tern"
        else
            warn "Couldn't install Bazaar. Install it later with: flatpak install flathub $bazaar_id"
        fi
    fi
else
    warn "Flatpak isn't installed, so Flathub and the Bazaar app store were skipped. Install flatpak and run this again."
fi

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
        # Arch's driver keeps video memory across sleep, which needs these (and GDM, if that's
        # the login screen, hides Wayland sessions, Tern included, without them).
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
            [ ${#missing_gpu[@]} -gt 0 ] && pacman_s "${missing_gpu[@]}"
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

# --- the latest niri --------------------------------------------------------------------------
# Live window previews in the overview and switcher need window capture, which niri's main
# branch has and the released niri doesn't yet. Build it (into ~/.local/bin/niri-tern) for the
# Tern session only; the system's niri stays for everything else. Run again, this pulls niri's
# latest and rebuilds when it changed. ~/Projects/niri, if you have one, is used as it is.
niri_src="${NIRI_SRC:-}"
if [ -z "$niri_src" ]; then
    niri_src="$HOME/Projects/niri"
    [ -d "$niri_src" ] || niri_src="${XDG_DATA_HOME:-$HOME/.local/share}/tern/niri"
fi
niri_tern="$HOME/.local/bin/niri-tern"
build_niri=0
if [ -n "${TERN_NIRI:-}" ]; then
    build_niri="$TERN_NIRI"
elif [ -x "$niri_tern" ]; then
    build_niri=1 # built before: keep it current
else
    echo "Tern can build the latest niri for live window previews in the overview and switcher"
    echo "(the released niri shows app icons there instead). It takes about 10 minutes."
    ask "Build the latest niri?" && build_niri=1
fi
if [ "$build_niri" = 1 ]; then
    rebuild=0
    if [ -d "$niri_src/.git" ]; then
        before=$(git -C "$niri_src" rev-parse HEAD)
        if [ "$niri_src" != "$HOME/Projects/niri" ]; then
            git -C "$niri_src" pull -q --ff-only || warn "Couldn't update niri's code; building what's there"
        fi
        [ "$(git -C "$niri_src" rev-parse HEAD)" != "$before" ] && rebuild=1
    else
        say "Downloading niri to $niri_src"
        git clone -q --depth 1 https://github.com/niri-wm/niri.git "$niri_src"
        rebuild=1
    fi
    [ -x "$niri_tern" ] || rebuild=1
    if [ "$rebuild" = 1 ]; then
        # PipeWire's Rust bindings are generated with libclang
        if ! ldconfig -p 2>/dev/null | grep 'libclang\.so' >/dev/null && have pacman; then
            pacman_s clang
        fi
        if NIRI_SRC="$niri_src" "$src/bin/tern" niri; then
            ok "The Tern session uses niri from $niri_src from your next login"
        else
            warn "Building niri didn't work, so Tern keeps the system's niri (app icons, not window previews)."
        fi
    else
        ok "niri for Tern is up to date ($("$niri_tern" --version 2>/dev/null))"
    fi
fi

# The login screen entry, and a launcher for tern-session where login screens look for programs
# (they usually don't search ~/.local/bin). The launcher is root's own small file, not a link to
# yours: an older install's link is replaced.
session_file=/usr/share/wayland-sessions/tern.desktop
launcher=/usr/local/bin/tern-session
portal_file=/usr/share/xdg-desktop-portal/portals/tern.portal
if ! cmp -s "$src/session/tern.desktop" "$session_file" 2>/dev/null || ! { [ ! -L "$launcher" ] && cmp -s "$src/session/tern-session-launcher" "$launcher" 2>/dev/null; } || ! cmp -s "$src/session/tern.portal" "$portal_file" 2>/dev/null; then
    say "Adding Tern to the login screen, and its permission prompts for apps (needs your password):"
    echo "    sudo install -Dm644 $src/session/tern.desktop $session_file"
    echo "    sudo install -Dm755 $src/session/tern-session-launcher $launcher"
    echo "    sudo install -Dm644 $src/session/tern.portal $portal_file"
    if ask "Go ahead?"; then
        sudo install -Dm644 "$src/session/tern.desktop" "$session_file"
        sudo rm -f "$launcher" # an older install's link, which install would write through
        sudo install -Dm755 "$src/session/tern-session-launcher" "$launcher"
        sudo install -Dm644 "$src/session/tern.portal" "$portal_file"
        "$HOME/.local/bin/tern-settings" --privacy-prompts on || true
        ok "Tern is on the login screen"
    else
        warn "Skipped: run those commands yourself to log in to Tern."
    fi
fi

# --- a login screen --------------------------------------------------------------------------
# A minimal install has no login screen (display manager), so offer greetd with ReGreet: a small
# GTK login screen shown by cage (a kiosk compositor), with no desktop environment behind it.
# It lists Tern from the session file above. Fingerprint login goes through greetd's PAM stack:
# touch the sensor, or type the password after 10 seconds (or right away with no finger
# enrolled). A login screen that's already set up is left alone.
dm_link=/etc/systemd/system/display-manager.service
greeter_pkgs=(greetd greetd-regreet cage fprintd)
# GTK needs at least one font; a minimal install may have none.
[ -n "$(fc-list 2>/dev/null | head -1)" ] || greeter_pkgs+=(noto-fonts)
greeter=0
if [ -e "$dm_link" ]; then
    ok "Login screen: $(basename "$(readlink -f "$dm_link")" .service)"
elif have pacman; then
    say "No login screen (display manager) is set up, so you'd only get a text console at boot."
    echo "    sudo pacman -S --needed ${greeter_pkgs[*]}"
    echo "    /etc/greetd/config.toml: ReGreet in cage; /etc/pam.d/greetd: fingerprint first"
    echo "    sudo systemctl enable greetd.service"
    if [ -n "${TERN_GREETER:-${TERN_GDM:-}}" ]; then
        greeter="${TERN_GREETER:-${TERN_GDM:-}}"
    elif ask "Install greetd with ReGreet as the login screen (with fingerprint login)?"; then
        greeter=1
    fi
    if [ "$greeter" = 1 ]; then
        pacman_s "${greeter_pkgs[@]}"
        printf '%s\n' '[terminal]' 'vt = 1' '' '[default_session]' \
            'command = "cage -s -mlast -- regreet"' 'user = "greeter"' |
            sudo tee /etc/greetd/config.toml >/dev/null
        # pam_fprintd before the password; it moves on at once when no finger is enrolled.
        if ! grep -q pam_fprintd /etc/pam.d/greetd 2>/dev/null; then
            sudo sed -i -E '0,/^auth[[:space:]]+include/s//auth       sufficient   pam_fprintd.so max-tries=1 timeout=10\n&/' /etc/pam.d/greetd
        fi
        sudo systemctl enable greetd.service
        ok "ReGreet is the login screen from the next boot"
        reboot=1
    else
        warn "Skipped: without a login screen, start Tern from the console with:  tern-session"
    fi
else
    warn "No login screen (display manager) is set up. Install and enable one (greetd, GDM, SDDM...)"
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
    if [ -f /usr/lib/systemd/system/bluetooth.service ] && [ -n "$(ls -A /sys/class/bluetooth 2>/dev/null)" ] &&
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
        pacman -Q firewalld >/dev/null 2>&1 || pacman_s firewalld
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

# --- ~/.local/bin on PATH --------------------------------------------------------------------
# Tern's programs are in ~/.local/bin, and its key bindings, menus and the 'tern' command find
# them by name. A fresh Arch install doesn't put that folder on PATH, so add it to your login
# shell's profile (read at every login, including the Tern session's), once.
case ":$PATH:" in
*":$HOME/.local/bin:"*) ;;
*)
    case "$(basename "${SHELL:-bash}")" in
    zsh) profile="$HOME/.zprofile" ;;
    fish) profile="${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/tern-path.fish" ;;
    bash)
        # The first of these bash reads at login; a new ~/.bash_profile would hide ~/.profile
        # (and anything it loads, such as ~/.bashrc) from it.
        profile="$HOME/.profile"
        for f in "$HOME/.bash_profile" "$HOME/.bash_login"; do
            if [ -f "$f" ]; then
                profile="$f"
                break
            fi
        done
        ;;
    *) profile="$HOME/.profile" ;;
    esac
    if ! grep -qs '\.local/bin' "$profile"; then
        mkdir -p "$(dirname "$profile")"
        if [ "${profile##*.}" = fish ]; then
            printf '%s\n' "$path_marker" 'fish_add_path -g ~/.local/bin' >>"$profile"
        else
            printf '%s\n' "$path_marker" 'export PATH="$HOME/.local/bin:$PATH"' >>"$profile"
        fi
        ok "Added ~/.local/bin to your PATH in ${profile/#$HOME/\~} (from your next login)"
    fi
    ;;
esac

echo
bold "Tern is installed."
if [ "$greeter" = 1 ]; then
    echo "  • For fingerprint login, enroll a finger first with:  fprintd-enroll"
    echo "  • Reboot, choose \"Tern\" in the session list on the login screen, and log in."
elif [ "$reboot" = 1 ]; then
    echo "  • Reboot, pick \"Tern\" on the login screen, and log in."
else
    echo "  • Log out, pick \"Tern\" on the login screen, and log in."
fi
echo "  • Super+Tab or tap Super for the overview, Super+Space to search, Super+, for Tern Settings."
echo "  • Update later with:  tern update   (or run this installer again)"
