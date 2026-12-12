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
# asking), then Tern in the new system. Otherwise it checks the computer, shows one checklist of
# what it would set up (packages, graphics drivers, a login screen, the network and Bluetooth
# services, a firewall...), asks for sudo once, and does it all, building Tern from source into
# ~/.local. Run it again any time to update.
#
# Needs nothing beyond what the Arch install USB has: bash, coreutils and a terminal. Each step's
# output goes to a log (its path is shown if a step fails).
#
# Environment: TERN_DIR (where the code goes, default ~/.local/share/tern/src),
# TERN_YES=1 (answer yes to every question), TERN_COSMIC=1 or 0 (the COSMIC apps),
# TERN_GREETER=1 or 0 (Tern's login screen: on by default when there's none, off when there's
# another to switch from),
# TERN_FIREWALL=1 or 0 (firewalld, offered only when no firewall is on),
# TERN_NIRI=1 or 0 (building the latest niri, for live window previews),
# TERN_KEYRING=1 or 0 (GNOME Keyring, unlocked at login; on unless 0),
# TERN_POWERD=1 or 0 (tern-powerd, for the Dynamic power profile),
# TERN_LOOKS=1 or 0 (more fonts and cursor themes for the Theme page),
# TERN_USER (run as root: the account to install Tern for, made if it doesn't exist),
# TERN_REINSTALL=1 and TERN_UNINSTALL=1 (the same as the options), TERN_LOG (the log file),
# NO_COLOR=1 (plain output).
set -euo pipefail

REPO_URL="https://github.com/alastairtech/tern.git"
SCRIPT_URL="https://raw.githubusercontent.com/alastairtech/tern/main/install.sh"
TERN_DIR="${TERN_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/tern/src}"
STARTED=$SECONDS

# ============================================================================================
# The look: colours, glyphs and widgets, in plain bash (no dialog, no tput)
# ============================================================================================

# FANCY: draw spinners, menus and colour. INTERACTIVE: there's a keyboard to ask (/dev/tty, so
# questions work through `curl | bash`, where stdin is the script).
FANCY=0
if [ -t 1 ] && [ "${TERM:-dumb}" != dumb ] && [ -z "${NO_COLOR:-}" ]; then FANCY=1; fi
INTERACTIVE=0
if { : </dev/tty; } 2>/dev/null; then INTERACTIVE=1; fi
UTF8=0
case "${LC_ALL:-${LC_CTYPE:-${LANG:-}}}" in *[Uu][Tt][Ff]-8* | *[Uu][Tt][Ff]8*) UTF8=1 ;; esac
[ "$UTF8" = 1 ] || case "$(locale charmap 2>/dev/null)" in UTF-8) UTF8=1 ;; esac
# The Linux console's font has box drawing and blocks but few other symbols.
CONSOLE=0
[ "${TERM:-}" = linux ] && CONSOLE=1

CLR="" RST="" BOLD="" DIM="" ACC="" OKC="" ERRC="" WARNC="" RED="" WHITE="" INV="" HIDE="" SHOW=""
GRAD=()
if [ "$FANCY" = 1 ]; then
    CLR=$'\r\033[K' RST=$'\033[0m' BOLD=$'\033[1m' DIM=$'\033[2m' INV=$'\033[7m' HIDE=$'\033[?25l' SHOW=$'\033[?25h'
    if [ "$CONSOLE" = 1 ]; then
        ACC=$'\033[1;34m' OKC=$'\033[1;32m' ERRC=$'\033[1;31m' WARNC=$'\033[1;33m' RED=$'\033[31m' WHITE=$'\033[1;37m'
        GRAD=("$ACC" "$ACC" "$ACC" "$ACC" "$ACC" "$ACC")
    elif [[ "${COLORTERM:-}" =~ ^(truecolor|24bit)$ ]]; then
        # Tern's blue accent, the logo's red ring and white bird
        ACC=$'\033[38;2;106;167;248m' OKC=$'\033[38;2;140;207;126m' ERRC=$'\033[38;2;232;104;104m'
        WARNC=$'\033[38;2;240;166;74m' RED=$'\033[38;2;217;30;40m' WHITE=$'\033[1;38;2;251;251;251m'
        for c in "176;208;255" "150;192;253" "128;180;250" "106;167;248" "90;150;238" "76;134;226"; do
            GRAD+=($'\033[1;38;2;'"$c"'m')
        done
    else
        ACC=$'\033[38;5;75m' OKC=$'\033[38;5;114m' ERRC=$'\033[38;5;167m' WARNC=$'\033[38;5;215m'
        RED=$'\033[38;5;160m' WHITE=$'\033[1;38;5;231m'
        for c in 153 117 111 75 69 68; do GRAD+=($'\033[1;38;5;'"$c"'m'); done
    fi
fi

if [ "$UTF8" = 1 ] && [ "$CONSOLE" = 0 ]; then
    G_OK="✓" G_FAIL="✗" G_WARN="!" G_ARROW="›" G_DOT="•" G_TODO="○" G_ON="◉" G_OFF="○" G_SKIP="·"
    G_RULE="━" G_LINE="─" G_ELL="…" SPIN=(⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏)
    BOX=(╭ ╮ ╰ ╯ │ ─)
elif [ "$UTF8" = 1 ]; then
    G_OK="√" G_FAIL="x" G_WARN="!" G_ARROW=">" G_DOT="•" G_TODO="o" G_ON="[x]" G_OFF="[ ]" G_SKIP="-"
    G_RULE="═" G_LINE="─" G_ELL="~" SPIN=('|' '/' '-' '\')
    BOX=(┌ ┐ └ ┘ │ ─)
else
    G_OK="+" G_FAIL="x" G_WARN="!" G_ARROW=">" G_DOT="*" G_TODO="o" G_ON="[x]" G_OFF="[ ]" G_SKIP="-"
    G_RULE="=" G_LINE="-" G_ELL="~" SPIN=('|' '/' '-' '\')
    BOX=(+ + + + '|' -)
fi

cols() {
    local c=""
    # no terminal (ssh without -t, a CI job): /dev/tty can't even be opened
    if [ "$INTERACTIVE" = 1 ]; then c=$(stty size 2>/dev/null </dev/tty | cut -d' ' -f2) || true; fi
    [[ "$c" =~ ^[0-9]+$ ]] && [ "$c" -gt 20 ] || c=80
    echo "$c"
}
# pad TEXT WIDTH: TEXT and spaces up to WIDTH characters (printf's %-10s counts bytes, which
# the block and box characters here are several of).
pad() { printf '%s%*s' "$1" $(($2 > ${#1} ? $2 - ${#1} : 0)) ''; }
repeat() { local s="" i; for ((i = 0; i < $2; i++)); do s+=$1; done; printf '%s' "$s"; }
elapsed() {
    local s=$1
    if [ "$s" -ge 60 ]; then printf '%dm %02ds' $((s / 60)) $((s % 60)); else printf '%ds' "$s"; fi
}

say() { printf '   %s%s%s %s\n' "$ACC" "$G_DOT" "$RST" "$*"; }
ok() { printf '   %s%s%s %s\n' "$OKC" "$G_OK" "$RST" "$*"; }
todo() { printf '   %s%s%s %s\n' "$ACC" "$G_TODO" "$RST" "$*"; }
note() { printf '     %s%s%s\n' "$DIM" "$*" "$RST"; }
warn() { printf '   %s%s%s %s\n' "$WARNC" "$G_WARN" "$RST" "$*" >&2; }
die() {
    printf '\n   %s%s %s%s\n' "$ERRC$BOLD" "$G_FAIL" "$*" "$RST" >&2
    [ -s "${LOG:-}" ] && printf '     %sThe full log is in %s%s\n' "$DIM" "$LOG" "$RST" >&2
    exit 1
}
have() { command -v "$1" >/dev/null 2>&1; }
# Whether a system service is enabled, from this system's own unit files. Inside the new system
# on the Arch USB (arch-chroot shares the USB's /run), plain systemctl asks the USB's systemd,
# which answers for the USB: iwd is enabled there, for one, and doesn't exist here.
enabled() { systemctl --root=/ is-enabled -q "$1" 2>/dev/null; }

section() {
    local w
    w=$(($(cols) - 8 - ${#1}))
    [ "$w" -gt 50 ] && w=50
    [ "$w" -lt 3 ] && w=3
    printf '\n %s%s%s %s%s%s %s%s%s\n\n' "$ACC" "$G_RULE$G_RULE" "$RST" "$BOLD" "$1" "$RST" "$DIM" "$(repeat "$G_LINE" "$w")" "$RST"
}

# A box around a title and lines of plain text.
card() {
    local title=$1 w=${#1} l
    shift
    for l in "$@"; do [ ${#l} -gt "$w" ] && w=${#l}; done
    w=$((w + 4))
    printf '   %s%s%s%s\n' "$ACC" "${BOX[0]}" "$(repeat "${BOX[5]}" "$w")" "${BOX[1]}$RST"
    printf '   %s%s%s  %s%s%s  %s%s%s\n' "$ACC" "${BOX[4]}" "$RST" "$BOLD" "$(pad "$title" $((w - 4)))" "$RST" "$ACC" "${BOX[4]}" "$RST"
    printf '   %s%s%s%*s%s%s%s\n' "$ACC" "${BOX[4]}" "$RST" "$w" "" "$ACC" "${BOX[4]}" "$RST"
    for l in "$@"; do
        printf '   %s%s%s  %s  %s%s%s\n' "$ACC" "${BOX[4]}" "$RST" "$(pad "$l" $((w - 4)))" "$ACC" "${BOX[4]}" "$RST"
    done
    printf '   %s%s%s%s\n' "$ACC" "${BOX[2]}" "$(repeat "${BOX[5]}" "$w")" "${BOX[3]}$RST"
}

# The tern from Tern's logo (sampled from assets/logo), and the wordmark.
BIRD=(
    '     ███▄▄▄▄▄'
    '       ▀▀███████▄▄▄'
    '           ▀█████████▄'
    '              ▀████████▄'
    '               ▀██████████'
    '               ▄████████▀'
    '               █████████'
    '              ▄███████▀'
    '             ▄█████████'
    '          ▄▄▄███████████▄▄▄▄'
    '  ▄▄▄▄▄█████████████████▀▀▀'
    '    ▀▀        ▀▀▀▀▀▀'
)
WORD=(
    '████████╗███████╗██████╗ ███╗   ██╗'
    '╚══██╔══╝██╔════╝██╔══██╗████╗  ██║'
    '   ██║   █████╗  ██████╔╝██╔██╗ ██║'
    '   ██║   ██╔══╝  ██╔══██╗██║╚██╗██║'
    '   ██║   ███████╗██║  ██║██║ ╚████║'
    '   ╚═╝   ╚══════╝╚═╝  ╚═╝╚═╝  ╚═══╝'
)
banner() {
    local sub=$1 i rule tag
    if [ "$UTF8" != 1 ]; then
        printf '\n   %sTERN DESKTOP%s  %s%s%s\n' "$BOLD" "$RST" "$DIM" "$sub" "$RST"
        return
    fi
    rule="$RED$(repeat "$G_RULE" 9)$RST"
    tag="$rule  ${WHITE}D E S K T O P$RST  $rule"
    echo
    if [ "$(cols)" -ge 74 ]; then
        # the bird on the left, the wordmark beside it
        # the subtitle centred under the 35-column wordmark
        local centred
        centred="$(printf '%*s' $(((35 - ${#sub}) / 2)) '')$DIM$sub$RST"
        local right=("" "" "${WORD[@]}" "" "$tag" "$centred" "")
        for i in "${!BIRD[@]}"; do
            local r=${right[$i]}
            if [ "$i" -ge 2 ] && [ "$i" -le 7 ]; then r="${GRAD[$((i - 2))]:-}$r$RST"; fi
            printf '  %s%s%s  %s\n' "$WHITE" "$(pad "${BIRD[$i]}" 30)" "$RST" "$r"
        done
    else
        for i in "${!WORD[@]}"; do printf '   %s%s%s\n' "${GRAD[$i]:-}" "${WORD[$i]}" "$RST"; done
        printf '   %s\n   %*s%s%s%s\n' "$tag" $(((35 - ${#sub}) / 2)) '' "$DIM" "$sub" "$RST"
    fi
}

# --- keys ---------------------------------------------------------------------------------------
# Sets KEY: up, down, left, right, enter, space, tab, esc, backspace, or the character typed.
read_key() {
    local k rest=""
    IFS= read -rsn1 k </dev/tty || { KEY=esc; return; }
    case "$k" in
    $'\e')
        IFS= read -rsn2 -t 0.05 rest </dev/tty || true
        case "$rest" in
        '[A' | 'OA') KEY=up ;;
        '[B' | 'OB') KEY=down ;;
        '[C' | 'OC') KEY=right ;;
        '[D' | 'OD') KEY=left ;;
        '') KEY=esc ;;
        *) KEY=other ;;
        esac
        ;;
    '') KEY=enter ;;
    ' ') KEY=space ;;
    $'\t') KEY=tab ;;
    $'\x7f' | $'\b') KEY=backspace ;;
    *) KEY=$k ;;
    esac
}

# The line a question leaves once answered.
answered() { printf '%s   %s%s%s %s  %s%s%s\n' "$CLR" "$OKC" "$G_OK" "$RST" "$1" "$ACC" "$2" "$RST"; }

# ask "question" [y|n]: yes/no, the default first. Without a keyboard, no (as before).
ask() {
    local q=$1 def=${2:-y} sel ans yes no
    if [ "${TERN_YES:-0}" = 1 ]; then
        answered "$q" Yes
        return 0
    fi
    [ "$INTERACTIVE" = 1 ] || return 1
    if [ "$FANCY" != 1 ]; then
        read -r -p "   $q [$([ "$def" = y ] && echo Y/n || echo y/N)] " ans </dev/tty || ans=n
        [ -n "$ans" ] || ans=$def
        [[ "$ans" =~ ^[Yy] ]]
        return
    fi
    [ "$def" = y ] && sel=0 || sel=1
    # one line, so it can be redrawn in place
    local avail=$(($(cols) - 18))
    [ ${#q} -gt "$avail" ] && [ "$avail" -gt 10 ] && q="${q:0:$((avail - 1))}$G_ELL"
    printf '%s' "$HIDE"
    while :; do
        if [ "$sel" = 0 ]; then
            yes="$ACC$INV Yes $RST" no="$DIM No $RST"
        else
            yes="$DIM Yes $RST" no="$ACC$INV No $RST"
        fi
        printf '\r\033[K   %s?%s %s%s%s  %s %s' "$ACC" "$RST" "$BOLD" "$q" "$RST" "$yes" "$no"
        read_key
        case "$KEY" in
        left | right | tab | h | l) sel=$((1 - sel)) ;;
        y | Y) sel=0 && break ;;
        n | N) sel=1 && break ;;
        enter) break ;;
        esac
    done
    printf '%s' "$SHOW"
    answered "$q" "$([ "$sel" = 0 ] && echo Yes || echo No)"
    return "$sel"
}

# choose VAR "question" "label<TAB>detail"...: an arrow-key menu; VAR gets the index chosen.
choose() {
    local __var=$1 q=$2 __n __i __w=0 __sel=0 __drawn=0 __label __detail
    shift 2
    local __items=("$@")
    __n=${#__items[@]}
    for __i in "${!__items[@]}"; do
        __label=${__items[$__i]%%$'\t'*}
        [ ${#__label} -gt "$__w" ] && __w=${#__label}
    done
    if [ "$FANCY" != 1 ]; then
        echo "   $q"
        for __i in "${!__items[@]}"; do
            __label=${__items[$__i]%%$'\t'*} __detail=""
            [[ "${__items[$__i]}" == *$'\t'* ]] && __detail=${__items[$__i]#*$'\t'}
            printf '     %d) %s  %s\n' $((__i + 1)) "$(pad "$__label" "$__w")" "$__detail"
        done
        while :; do
            read -r -p "   Number: " __i </dev/tty || die "Stopped: nothing was changed."
            [[ "$__i" =~ ^[0-9]+$ ]] && [ "$__i" -ge 1 ] && [ "$__i" -le "$__n" ] && break
            warn "Type one of the numbers above."
        done
        printf -v "$__var" '%s' $((__i - 1))
        return
    fi
    printf '   %s?%s %s%s%s\n' "$ACC" "$RST" "$BOLD" "$q" "$RST"
    printf '%s' "$HIDE"
    while :; do
        [ "$__drawn" = 1 ] && printf '\r\033[%dA' "$__n"
        for __i in "${!__items[@]}"; do
            __label=${__items[$__i]%%$'\t'*} __detail=""
            [[ "${__items[$__i]}" == *$'\t'* ]] && __detail=${__items[$__i]#*$'\t'}
            if [ "$__i" = "$__sel" ]; then
                printf '\r\033[K     %s%s %s%s%s  %s\n' "$ACC" "$G_ARROW" "$BOLD" "$(pad "$__label" "$__w")" "$RST" "$__detail"
            else
                printf '\r\033[K       %s  %s%s%s\n' "$(pad "$__label" "$__w")" "$DIM" "$__detail" "$RST"
            fi
        done
        printf '\r\033[K     %sUp/Down to move, Enter to choose%s' "$DIM" "$RST"
        __drawn=1
        read_key
        case "$KEY" in
        up | k) __sel=$(((__sel - 1 + __n) % __n)) ;;
        down | j | tab) __sel=$(((__sel + 1) % __n)) ;;
        [1-9]) [ "$KEY" -le "$__n" ] && __sel=$((KEY - 1)) ;;
        enter) break ;;
        esc | q) printf '%s\n' "$SHOW" && die "Stopped: nothing was changed." ;;
        esac
    done
    printf '%s\r\033[%dA\033[J' "$SHOW" "$__n"
    printf '\033[1A'
    answered "$q" "${__items[$__sel]%%$'\t'*}"
    printf -v "$__var" '%s' "$__sel"
}

# prompt VAR "question" [default] [check-function] [what's wrong]: a line of text, the default
# already typed in (and editable).
prompt() {
    local __var=$1 __q=$2 __def=${3:-} __check=${4:-} __err=${5:-} __ans __lines=0
    while :; do
        if [ "$FANCY" = 1 ]; then
            IFS= read -e -r -i "$__def" -p $'   \001'"$ACC"$'\002?\001'"$RST$BOLD"$'\002 '"$__q"$'\001'"$RST"$'\002  \001'"$ACC"$'\002'"$G_ARROW"$'\001'"$RST"$'\002 ' __ans </dev/tty ||
                die "Stopped: nothing was changed."
        else
            read -r -p "   $__q${__def:+ [$__def]}: " __ans </dev/tty || die "Stopped: nothing was changed."
            [ -n "$__ans" ] || __ans=$__def
        fi
        __lines=$((__lines + 1))
        if [ -z "$__check" ] || "$__check" "$__ans"; then break; fi
        printf '     %s%s %s%s\n' "$ERRC" "$G_FAIL" "$__err" "$RST"
        __lines=$((__lines + 1))
        __def=$__ans
    done
    if [ "$FANCY" = 1 ]; then
        printf '\033[%dA\r\033[J' "$__lines"
        answered "$__q" "$__ans"
    fi
    printf -v "$__var" '%s' "$__ans"
}

# Reads a password, showing a dot for each character.
read_hidden() {
    local __v=$1 __s="" __k
    printf '\r\033[K   %s?%s %s%s%s  %s%s%s ' "$ACC" "$RST" "$BOLD" "$2" "$RST" "$ACC" "$G_ARROW" "$RST"
    while IFS= read -rsn1 __k </dev/tty; do
        case "$__k" in
        '') break ;;
        $'\x7f' | $'\b')
            if [ -n "$__s" ]; then
                __s=${__s%?}
                printf '\b \b'
            fi
            ;;
        $'\e') IFS= read -rsn2 -t 0.05 __k </dev/tty || true ;; # arrow keys: ignored
        *)
            __s+=$__k
            printf '%s' "$G_DOT"
            ;;
        esac
    done
    echo
    printf -v "$__v" '%s' "$__s"
}

# secret VAR "question": asked twice, not shown.
secret() {
    local __var=$1 __a __b __lines=0
    while :; do
        if [ "$FANCY" = 1 ]; then
            read_hidden __a "$2"
            read_hidden __b "Again, to check"
        else
            read -rs -p "   $2: " __a </dev/tty
            echo
            read -rs -p "   Again, to check: " __b </dev/tty
            echo
        fi
        __lines=$((__lines + 2))
        [ -n "$__a" ] && [ "$__a" = "$__b" ] && break
        printf '     %s%s They didn'"'"'t match, or were empty. Try again.%s\n' "$ERRC" "$G_FAIL" "$RST"
        __lines=$((__lines + 1))
    done
    if [ "$FANCY" = 1 ]; then
        printf '\033[%dA\r\033[J' "$__lines"
        answered "$2" "$(repeat "$G_DOT" 8)"
    fi
    printf -v "$__var" '%s' "$__a"
}

# --- running steps --------------------------------------------------------------------------------
# Every step's output goes to the log; on screen a spinner shows the step, its latest line of
# output and the time it has taken.
LOG="${TERN_LOG:-}"
if [ -z "$LOG" ]; then
    LOG=$(mktemp "${TMPDIR:-/tmp}/tern-install.XXXXXX") && mv "$LOG" "$LOG.log" && LOG="$LOG.log"
fi
: >>"$LOG"
RUN_PID="" SUDO_KEEP="" RC=0
EXIT_HOOKS=()

kill_tree() {
    local c
    for c in $(pgrep -P "$1" 2>/dev/null); do kill_tree "$c"; done
    kill "$1" 2>/dev/null || true
}
cleanup() {
    local h
    [ -n "$RUN_PID" ] && kill_tree "$RUN_PID"
    [ -n "$SUDO_KEEP" ] && kill "$SUDO_KEEP" 2>/dev/null
    for h in "${EXIT_HOOKS[@]}"; do eval "$h" || true; done
    if [ "$FANCY" = 1 ]; then printf '%s' "$SHOW"; fi
    [ "$INTERACTIVE" = 1 ] && stty echo </dev/tty 2>/dev/null
    return 0
}
trap cleanup EXIT
trap 'printf "\n"; exit 130' INT TERM HUP

# _run "label" command...: sets RC. Never called in a condition (`if`, `||`): bash would then
# ignore `set -e` inside the step, and a failing command in it would go unnoticed.
_run() {
    local label=$1 step t0=$SECONDS i=0 line="" avail detail
    shift
    step=$(mktemp)
    printf '\n=== %s (%s)\n' "$label" "$(date '+%H:%M:%S')" >>"$LOG"
    RC=0
    ("$@") </dev/null >"$step" 2>&1 &
    RUN_PID=$!
    if [ "$FANCY" = 1 ]; then
        printf '%s' "$HIDE"
        while kill -0 "$RUN_PID" 2>/dev/null; do
            if [ $((i % 3)) = 0 ]; then
                # the latest line of output, without colours or progress-bar carriage returns
                line=$(tail -c 400 "$step" 2>/dev/null | tr '\r' '\n' | sed -e 's/\x1b\[[0-9;?]*[A-Za-z]//g' -e 's/^[[:space:]]*//' | grep -v '^$' | tail -n1) || true
            fi
            avail=$(($(cols) - ${#label} - 20))
            detail=""
            if [ "$avail" -gt 10 ] && [ -n "$line" ]; then
                detail=${line:0:$avail}
                [ ${#line} -gt "$avail" ] && detail="${detail:0:$((avail - 1))}$G_ELL"
                detail="  $DIM$detail$RST"
            fi
            printf '\r\033[K   %s%s%s %s%s  %s%s%s' "$ACC" "${SPIN[$((i % ${#SPIN[@]}))]}" "$RST" "$label" "$detail" "$DIM" "$(elapsed $((SECONDS - t0)))" "$RST"
            i=$((i + 1))
            sleep 0.1
        done
        printf '%s' "$SHOW"
    else
        printf '   %s %s\n' "$G_DOT" "$label"
        tail -n +1 -f --pid="$RUN_PID" "$step" 2>/dev/null | sed 's/^/     /' || true
    fi
    wait "$RUN_PID" || RC=$?
    RUN_PID=""
    cat "$step" >>"$LOG"
    if [ "$RC" = 0 ]; then
        printf '%s   %s%s%s %s  %s%s%s\n' "$CLR" "$OKC" "$G_OK" "$RST" "$label" "$DIM" "$(elapsed $((SECONDS - t0)))" "$RST"
    else
        printf '%s   %s%s %s%s\n' "$CLR" "$ERRC" "$G_FAIL" "$label" "$RST"
        if [ "$FANCY" = 1 ]; then
            tail -n 15 "$step" | sed -e 's/\x1b\[[0-9;?]*[A-Za-z]//g' -e "s/^/     $DIM/" -e "s/\$/$RST/"
        fi
        echo "=== failed with status $RC" >>"$LOG"
    fi
    rm -f "$step"
}
# run "label" command...: a step that must work (the install stops if it doesn't).
run() {
    _run "$@"
    [ "$RC" = 0 ] || die "The install stopped there. Fix what's above, then run this again."
}
# try "label" command...: a step that may fail; RC says how it went.
try() { _run "$@"; }

# sudo once, up front, kept fresh while the steps run.
sudo_start() {
    [ "$(id -u)" = 0 ] && return 0
    [ -z "$SUDO_KEEP" ] || return 0
    if ! sudo -n true 2>/dev/null; then
        [ "$INTERACTIVE" = 1 ] || die "sudo needs a password and there's no terminal to type it in. Run this from a terminal (with ssh: ssh -t)."
        note "Some steps change the system, so sudo needs your password (once)."
        sudo -v -p "   ${ACC}?${RST} ${BOLD}Password for $USER${RST}  ${ACC}${G_ARROW}${RST} " </dev/tty ||
            die "sudo didn't accept the password."
    fi
    (while sleep 45; do
        kill -0 $$ 2>/dev/null || exit 0
        sudo -n -v 2>/dev/null || exit 0
    done) &
    SUDO_KEEP=$!
}

# ============================================================================================
# Options
# ============================================================================================

for arg in "$@"; do
    case "$arg" in
    --reinstall) TERN_REINSTALL=1 ;;
    --uninstall) TERN_UNINSTALL=1 ;;
    -h | --help)
        banner "installer"
        echo
        echo "   Installs Tern Desktop, or updates it when it's installed. Run it again any time."
        echo
        echo "   --reinstall   delete Tern's code, build and settings, then install it fresh"
        echo "   --uninstall   remove Tern (the packages and login screen it set up stay)"
        echo
        echo "   Through curl:  curl -fsSL $SCRIPT_URL | bash -s -- --reinstall"
        echo "   Answer yes to everything:  TERN_YES=1 (more settings at the top of this script)"
        exit 0
        ;;
    *) die "Unknown option: $arg (use --reinstall or --uninstall)" ;;
    esac
done
reinstall="${TERN_REINSTALL:-0}"
uninstall="${TERN_UNINSTALL:-0}"
[ "$reinstall" != 1 ] || [ "$uninstall" != 1 ] || die "Use --reinstall or --uninstall, not both."

# A run inside another (as the new account, or in the new system) gets a short header.
if [ "${TERN_SUBRUN:-0}" = 1 ]; then
    printf '\n   %sTern Desktop%s %s%s installing for %s%s\n' "$WHITE" "$RST" "$DIM" "$G_SKIP" "$USER" "$RST"
elif [ "$uninstall" = 1 ]; then
    banner "uninstaller"
else
    banner "installer"
fi

[ "$(uname -s)" = Linux ] || die "Tern runs on Linux."
have systemctl || die "Tern needs systemd (it runs as a systemd user session)."

valid_name() { [[ "$1" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] && [ "$1" != root ]; }

# ============================================================================================
# Fresh install from the Arch USB
# ============================================================================================
# Booted from the Arch install USB (archiso): put Arch on a disk, then Tern in it, in one run.
# Every question comes first; after the last (typing the disk's name to erase it) it runs on
# its own. UEFI only (systemd-boot), a whole disk, ext4, and LUKS encryption if you want it.
# Only as root: the USB has no other account, so a non-root run that sees /run/archiso is this
# script's second run, inside the new system for Tern's part (arch-chroot shares the USB's /run).
# TERN_IN_NEW_SYSTEM marks that run too.
if [ -d /run/archiso ] && [ "$(id -u)" -eq 0 ] && [ "${TERN_IN_NEW_SYSTEM:-0}" != 1 ]; then
    [ "$uninstall" != 1 ] || die "This is the Arch install USB: there's no Tern here to uninstall."

    section "Install Arch Linux and Tern"
    [ -d /sys/firmware/efi/efivars ] || die "This computer started the USB in legacy BIOS mode, and the installer needs UEFI.
     Turn off CSM / legacy boot in the firmware settings, then boot the USB again."
    ok "UEFI firmware"
    [ "$INTERACTIVE" = 1 ] || die "Run this from the computer's console, so it can ask questions."
    curl -fsI --max-time 10 https://archlinux.org >/dev/null ||
        die "No internet connection. For Wi-Fi run 'iwctl', then: station wlan0 connect YOUR-NETWORK"
    ok "Connected to the internet"
    timedatectl set-ntp true 2>/dev/null || true
    echo
    note "This erases a whole disk. Answer a few questions: nothing changes until the last one."
    echo

    # The disk. Not the USB this is running from, and not RAM disks or CD drives.
    boot_src=$(findmnt -no SOURCE /run/archiso/bootmnt 2>/dev/null || true)
    boot_disk=""
    [ -n "$boot_src" ] && boot_disk=$(lsblk -no PKNAME "$boot_src" 2>/dev/null | head -1)
    mapfile -t disks < <(lsblk -dpno NAME,TYPE,RO | awk '$2 == "disk" && $3 == 0 {print $1}' |
        grep -Ev '^/dev/(zram|loop|sr)' | grep -vx "/dev/${boot_disk:-none}" || true)
    [ ${#disks[@]} -gt 0 ] || die "No disk to install to was found."
    disk_items=()
    for d in "${disks[@]}"; do
        disk_items+=("$d"$'\t'"$(lsblk -dno SIZE "$d" | xargs)  $(lsblk -dno MODEL "$d" | xargs)")
    done
    choose n "Install to which disk?" "${disk_items[@]}"
    disk="${disks[$n]}"
    [ "$(lsblk -bdno SIZE "$disk")" -ge $((20 * 1024 ** 3)) ] || die "$disk is too small: Arch and Tern need at least 20 GB."

    encrypt=0
    note "Encryption keeps your files safe if the computer is lost or stolen;"
    note "you'd type a passphrase every time it starts."
    if ask "Encrypt the disk?"; then
        encrypt=1
        secret luks_pass "Disk passphrase"
    fi

    prompt name "Your account name" "" valid_name "Use lowercase letters, digits, - and _ (and not 'root'), e.g. alex."
    secret user_pass "Password for $name"

    prompt host "Computer name" "tern"
    tz_guess=$(curl -fs --max-time 5 https://ipapi.co/timezone 2>/dev/null || true)
    [ -f "/usr/share/zoneinfo/$tz_guess" ] || tz_guess=UTC
    valid_tz() { [ -n "$1" ] && [ -f "/usr/share/zoneinfo/$1" ]; }
    prompt tz "Time zone" "$tz_guess" valid_tz "Not a time zone. Examples: Australia/Melbourne, Europe/London, America/New_York."
    case "$tz" in
    Australia/*) locale_guess=en_AU.UTF-8 ;;
    Europe/London) locale_guess=en_GB.UTF-8 ;;
    Pacific/Auckland) locale_guess=en_NZ.UTF-8 ;;
    America/Toronto | America/Vancouver) locale_guess=en_CA.UTF-8 ;;
    *) locale_guess=en_US.UTF-8 ;;
    esac
    valid_locale() { [ -n "$1" ] && grep -q "^$1 " /usr/share/i18n/SUPPORTED 2>/dev/null; }
    prompt locale "Language and formats" "$locale_guess" valid_locale "Not a locale. Examples: en_AU.UTF-8, en_US.UTF-8, de_DE.UTF-8."
    valid_keymap() { [ -n "$1" ] && localectl list-keymaps 2>/dev/null | grep -qx "$1"; }
    prompt keymap "Keyboard layout" "us" valid_keymap "Not a keyboard layout. Examples: us, uk, de."
    note "The COSMIC apps (from System76) suit Tern: Files, Text Editor, Terminal, Media Player,"
    note "Image Viewer and System Monitor. Only the apps, not the COSMIC desktop."
    cosmic=0
    ask "Install the COSMIC apps?" && cosmic=1

    section "Ready to install"
    summary=("Disk       $disk, $(lsblk -dno SIZE,MODEL "$disk" | xargs)"
        "           ERASED, ext4$([ "$encrypt" = 1 ] && echo ', encrypted')"
        "Account    $name (with sudo; root's password is locked)"
        "Computer   $host, $tz, $locale, keyboard $keymap"
        ""
        "Then       Tern, graphics drivers, Tern's login screen"
        "           (with fingerprint login), the latest niri,"
        "           NetworkManager, Bluetooth, firewalld, Flatpak"
        "           with Flathub and the Bazaar app store$([ "$cosmic" = 1 ] && echo ',')")
    [ "$cosmic" = 1 ] && summary+=("           the COSMIC apps")
    card "Arch Linux and Tern Desktop" "${summary[@]}"
    echo
    printf '   %s%s Everything on %s will be erased.%s\n' "$ERRC$BOLD" "$G_WARN" "$disk" "$RST"
    prompt confirm "Type $disk to go ahead"
    [ "$confirm" = "$disk" ] || die "Stopped: nothing was changed."

    on_err() { printf '\n   %s%s The install stopped (line %s) and the disk is half set up.%s\n     Run this again to start over. The log: %s\n' "$ERRC$BOLD" "$G_FAIL" "$1" "$RST" "$LOG" >&2; }
    trap 'on_err $LINENO' ERR
    EXIT_HOOKS+=('[ -d /mnt/var/log ] && cp "$LOG" /mnt/var/log/tern-install.log 2>/dev/null')

    section "Installing Arch Linux"
    case "$disk" in
    *[0-9]) esp="${disk}p1" root_part="${disk}p2" ;;
    *) esp="${disk}1" root_part="${disk}2" ;;
    esac
    root_dev="$root_part"
    [ "$encrypt" = 1 ] && root_dev=/dev/mapper/root

    # Let go of whatever is still using the disk (the USB may have turned on swap, LVM volumes,
    # RAID arrays or encrypted volumes it found there): the innermost first, then the disk is free.
    free_disk() {
        umount -R /mnt 2>/dev/null || true
        [ -e /dev/mapper/root ] && cryptsetup close root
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
        wipefs -af "$disk"
    }
    # A 1 GiB EFI system partition (the kernels live there, for systemd-boot) and the rest for Arch.
    partition() {
        sfdisk --wipe always "$disk" <<'EOF'
label: gpt
size=1GiB, type=uefi, name="EFI"
type=linux, name="root"
EOF
        # The kernel and udev can take a moment to show the new partitions.
        partprobe "$disk" 2>/dev/null || true
        udevadm settle
        for _ in $(seq 20); do
            [ -b "$esp" ] && [ -b "$root_part" ] && break
            sleep 0.5
        done
        [ -b "$esp" ] && [ -b "$root_part" ] || {
            echo "The new partitions on $disk didn't appear. Restart the USB and run this again."
            exit 1
        }
    }
    encrypt_root() {
        printf '%s' "$luks_pass" | cryptsetup luksFormat --type luks2 --batch-mode --key-file=- "$root_part"
        printf '%s' "$luks_pass" | cryptsetup open --key-file=- "$root_part" root
    }
    format() {
        mkfs.fat -F 32 -n EFI "$esp"
        mkfs.ext4 -F -L root "$root_dev"
        mount "$root_dev" /mnt
        mount --mkdir -o fmask=0077,dmask=0077 "$esp" /mnt/boot
    }
    run "Freeing $disk" free_disk
    run "Partitioning $disk" partition
    [ "$encrypt" = 1 ] && run "Encrypting the disk" encrypt_root
    run "Formatting" format

    # Arch itself. The rest (niri, drivers, login screen...) comes from Tern's part below.
    ucode=""
    grep -q GenuineIntel /proc/cpuinfo && ucode=intel-ucode
    grep -q AuthenticAMD /proc/cpuinfo && ucode=amd-ucode
    base_pkgs=(base linux linux-firmware sof-firmware cryptsetup sudo networkmanager git curl nano man-db)
    [ -n "$ucode" ] && base_pkgs+=("$ucode")
    run "Installing Arch Linux (a few minutes)" pacstrap -K /mnt "${base_pkgs[@]}"
    genfstab -U /mnt >>/mnt/etc/fstab

    setup_system() {
        ln -sf "/usr/share/zoneinfo/$tz" /mnt/etc/localtime
        arch-chroot /mnt hwclock --systohc
        sed -i "s/^#\\($locale \\)/\\1/" /mnt/etc/locale.gen
        arch-chroot /mnt locale-gen
        echo "LANG=$locale" >/mnt/etc/locale.conf
        echo "KEYMAP=$keymap" >/mnt/etc/vconsole.conf
        echo "$host" >/mnt/etc/hostname

        # Unlocking the disk at startup: the initramfs's own hooks (systemd-based or busybox-based,
        # whichever this mkinitcpio defaults to) and the matching kernel options.
        local hooks root_opts luks_uuid enc_hook ucode_line kind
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
        arch-chroot /mnt bootctl install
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
        arch-chroot /mnt systemctl enable systemd-boot-update.service NetworkManager.service
    }
    run "Setting up the system and boot loader" setup_system

    # The account, with sudo for wheel. root's password is locked: sudo is the way in.
    make_account() {
        arch-chroot /mnt useradd -m -G wheel -s /bin/bash "$name"
        printf '%s:%s\n' "$name" "$user_pass" | arch-chroot /mnt chpasswd
        mkdir -p /mnt/etc/sudoers.d
        printf '%%wheel ALL=(ALL:ALL) ALL\n' >/mnt/etc/sudoers.d/10-wheel
        chmod 440 /mnt/etc/sudoers.d/10-wheel
        arch-chroot /mnt passwd -q -l root
    }
    run "Making the account $name" make_account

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
    section "Installing Tern for $name"
    # However this run ends (an error, Ctrl-C, the terminal closing), take the passwordless sudo
    # rule off the new system again: left there, it would let the account sudo without a password.
    nopasswd=/mnt/etc/sudoers.d/99-tern-install
    EXIT_HOOKS+=('rm -f "$nopasswd" /mnt/var/tmp/tern-install.sh')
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
        "TERM='${TERM:-linux}' COLORTERM='${COLORTERM:-}' TERN_LOG=/var/tmp/tern-install-tern.log TERN_SUBRUN=1 TERN_IN_NEW_SYSTEM=1 TERN_YES=1 TERN_COSMIC=$cosmic TERN_GREETER=1 TERN_FIREWALL=1 TERN_NIRI=1 bash /var/tmp/tern-install.sh" \
        </dev/tty || status=$?
    rm -f "$nopasswd" /mnt/var/tmp/tern-install.sh
    trap - ERR
    if [ -f /mnt/var/tmp/tern-install-tern.log ]; then
        printf '\n=== Tern, installed as %s in the new system\n' "$name" >>"$LOG"
        cat /mnt/var/tmp/tern-install-tern.log >>"$LOG"
        rm -f /mnt/var/tmp/tern-install-tern.log
    fi

    cp "$LOG" /mnt/var/log/tern-install.log 2>/dev/null || true
    sync
    umount -R /mnt
    [ "$encrypt" = 1 ] && cryptsetup close root
    echo
    if [ "$status" -ne 0 ]; then
        warn "Arch is installed, but Tern's part stopped. Arch still starts: log in at the console as"
        warn "$name, then run:  curl -fsSL $SCRIPT_URL | bash"
        echo
    fi
    steps=("Remove the USB and restart.")
    [ "$encrypt" = 1 ] && steps+=("Type the disk passphrase when it asks.")
    if [ "$status" -eq 0 ]; then
        steps+=("Log in as $name on the login screen."
            "For fingerprint login, enroll a finger once you're in:"
            "    fprintd-enroll")
        title="Done in $(elapsed $((SECONDS - STARTED))). Welcome to Tern."
    else
        steps+=("Log in as $name (at the console if there's no login"
            "screen), connect to the internet, and run the command"
            "above to finish Tern. It picks up where this stopped.")
        title="Arch is installed. Tern needs finishing."
    fi
    steps+=("" "The install log is in /var/log/tern-install.log")
    card "$title" "${steps[@]}"
    echo
    ask "Restart now?" && systemctl reboot
    exit "$status"
fi

# ============================================================================================
# Run as root: an account to install for
# ============================================================================================
# Tern is installed for a user (in ~/.local, as a systemd user session), not for root. On a
# fresh minimal Arch install root is often the only account and there's no sudo, so make the
# account (or use one that exists), give it sudo, and carry on as it. machinectl gives it a
# real login session, which `tern update` needs (su and runuser don't start its user services).
if [ "$(id -u)" -eq 0 ]; then
    have pacman || die "Run this as yourself, not as root (it asks for your password when it needs to)."
    section "Choose an account"
    note "Tern is installed for a user account, not for root."
    echo
    name="${TERN_USER:-}"
    if [ -z "$name" ]; then
        [ "$INTERACTIVE" = 1 ] || die "Set TERN_USER to the account to install Tern for, or run this from a terminal."
        mapfile -t accounts < <(awk -F: '$3 >= 1000 && $3 < 60000 && $7 !~ /(nologin|false)$/ {print $1}' /etc/passwd)
        if [ ${#accounts[@]} -gt 0 ]; then
            items=()
            for a in "${accounts[@]}"; do items+=("$a"$'\t'"$(getent passwd "$a" | cut -d: -f5 | cut -d, -f1)"); done
            items+=("A new account"$'\t'"make one")
            choose n "Install Tern for which account?" "${items[@]}"
            [ "$n" -lt ${#accounts[@]} ] && name="${accounts[$n]}"
        fi
        [ -n "$name" ] || prompt name "Name for your new account" "" valid_name "Use lowercase letters, digits, - and _ (and not 'root'), e.g. alex."
    fi
    valid_name "$name" || die "'$name' isn't a valid account name (lowercase letters, digits, - and _, not root)."
    [ "$uninstall" != 1 ] || id "$name" >/dev/null 2>&1 || die "There's no account called $name."

    steps=()
    set_password=0
    if ! id "$name" >/dev/null 2>&1; then
        steps+=("Make the account $name")
        set_password=1
    elif [ "$(passwd -S "$name" 2>/dev/null | awk '{print $2}')" != P ]; then
        set_password=1 # an account with no usable password can't log in or use sudo
    fi
    [ "$set_password" = 0 ] || steps+=("Choose a password for $name")
    have sudo || steps+=("Install sudo")
    id -nG "$name" 2>/dev/null | grep -qw wheel || steps+=("Add $name to the wheel group")
    wheel_rule=/etc/sudoers.d/10-wheel
    grep -Eqs '^[[:space:]]*%wheel[[:space:]]+ALL' /etc/sudoers /etc/sudoers.d/* ||
        steps+=("Let the wheel group use sudo ($wheel_rule)")
    if [ ${#steps[@]} -gt 0 ]; then
        echo
        for s in "${steps[@]}"; do todo "$s"; done
        echo
        ask "Set up $name like this?" || die "Stopped: log in as a user with sudo and run this again."
        if ! id "$name" >/dev/null 2>&1; then run "Making the account $name" useradd -m -G wheel -s /bin/bash "$name"; fi
        if [ "$set_password" = 1 ]; then
            [ "$INTERACTIVE" = 1 ] || die "$name needs a password, and there's no terminal to type it in. Run 'passwd $name', then run this again."
            note "Choose a password for $name: you'll log in with it, and sudo asks for it."
            tries=0
            until passwd "$name" </dev/tty; do
                tries=$((tries + 1))
                [ "$tries" -lt 3 ] || die "No password set: run 'passwd $name', then run this again."
                warn "Try again."
            done
        fi
        have sudo || run "Installing sudo" pacman -S --needed --noconfirm sudo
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
    EXIT_HOOKS+=('rm -f "$script"')
    if [ -f "${BASH_SOURCE[0]:-}" ]; then
        cp "${BASH_SOURCE[0]}" "$script"
    else
        curl -fsSL "$SCRIPT_URL" -o "$script"
    fi
    chmod 755 "$script"
    pass=(-E TERN_SUBRUN=1 -E "TERM=${TERM:-linux}")
    [ -n "${COLORTERM:-}" ] && pass+=(-E "COLORTERM=$COLORTERM")
    TERN_REINSTALL="$reinstall" TERN_UNINSTALL="$uninstall"
    for v in TERN_YES TERN_COSMIC TERN_GREETER TERN_GDM TERN_FIREWALL TERN_NIRI TERN_POWERD TERN_LOOKS TERN_REINSTALL TERN_UNINSTALL NO_COLOR; do
        if [ -n "${!v:-}" ]; then pass+=(-E "$v=${!v}"); fi
    done
    echo
    say "Carrying on as $name"
    status=0
    # Its keyboard input is the terminal: through `curl | bash`, stdin is the script download.
    if [ "$INTERACTIVE" = 1 ]; then
        machinectl -q shell "${pass[@]}" "$name@.host" /bin/bash "$script" </dev/tty || status=$?
    else
        machinectl -q shell "${pass[@]}" "$name@.host" /bin/bash "$script" </dev/null || status=$?
    fi
    if [ "$status" -ne 0 ]; then
        warn "Couldn't finish as $name. Log in as $name and run:"
        warn "    curl -fsSL $SCRIPT_URL | bash"
    fi
    exit "$status"
fi

have sudo || die "This installer needs sudo. Run it as root once, and it sets up an account with sudo for you."

# ============================================================================================
# Reinstall and uninstall
# ============================================================================================
# What Tern puts in your home folder, the three system files that put it on the login screen, and
# one that stops fprintd before sleep.
# Packages, drivers, the login screen and services the installer set up stay: other desktops
# may use them. COSMIC default apps and ~/.config/niri are yours and stay too.
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
conf_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
# (Tern's data folder and the niri it built are handled in remove_tern: a reinstall keeps niri.)
tern_files=(
    "$HOME/.local/bin/tern" "$HOME/.local/bin/tern-shell" "$HOME/.local/bin/tern-lock"
    "$HOME/.local/bin/tern-wallpaper" "$HOME/.local/bin/tern-settings" "$HOME/.local/bin/tern-terminal"
    "$HOME/.local/bin/tern-session" "$HOME/.local/bin/tern-update"
    "$conf_dir/systemd/user/tern.service" "$conf_dir/systemd/user/tern-shell.service"
    "$conf_dir/systemd/user/tern-wallpaper.service" "$conf_dir/systemd/user/tern.service.wants"
    "$conf_dir/systemd/user/tern-update.service"
    "$data_dir/applications/tern-settings.desktop" "$data_dir/applications/tern-update.desktop"
)
# The PATH line this installer adds to your shell profile, below the marker.
path_marker="# Added by the Tern installer: its programs are in ~/.local/bin"
profiles=("$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.zprofile" "$HOME/.profile" "${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/tern-path.fish")
tern_system_files=(/usr/share/wayland-sessions/tern.desktop /usr/local/bin/tern-session
    /usr/share/xdg-desktop-portal/portals/tern.portal /usr/lib/systemd/system-sleep/tern-fprintd)
remove_tern() { # remove_tern KEEP_SETTINGS KEEP_NIRI
    systemctl --user disable --quiet tern-shell.service tern-wallpaper.service tern-update.service 2>/dev/null || true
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
    section "Uninstall Tern"
    if systemctl --user -q is-active tern.service 2>/dev/null; then
        die "You're in the Tern session. Log in to another desktop (or a text console), then run this again."
    fi
    todo "Tern's code and build, its programs in ~/.local/bin and its services"
    todo "Tern on the login screen, and Dynamic power (tern-powerd)"
    note "Packages, drivers, the login screen and the services it set up stay."
    echo
    ask "Uninstall Tern?" n || die "Stopped: nothing was removed."
    keep=1
    ask "Remove your settings too (${conf_dir/#$HOME/\~}/tern)?" n && keep=0
    echo
    unpath() {
        local f
        for f in "${profiles[@]}"; do
            if grep -qsF "$path_marker" "$f"; then sed -i "\\|^$path_marker\$|,+1d" "$f"; fi
        done
    }
    run "Removing Tern" remove_tern "$keep" 0
    run "Taking ~/.local/bin off your PATH" unpath
    present=()
    for f in "${tern_system_files[@]}"; do
        if [ -e "$f" ] || [ -L "$f" ]; then present+=("$f"); fi
    done
    if [ ${#present[@]} -gt 0 ]; then
        sudo_start
        run "Taking Tern off the login screen" sudo rm -f "${present[@]}"
    fi
    # tern-powerd: stopping it puts the CPU settings back as they were
    if [ -e /etc/systemd/system/tern-powerd.service ] || [ -e /usr/local/bin/tern-powerd ]; then
        sudo_start
        powerd_remove() {
            sudo systemctl disable --now tern-powerd.service 2>/dev/null || true
            sudo rm -rf /etc/systemd/system/tern-powerd.service /usr/local/bin/tern-powerd /var/lib/tern-powerd
            sudo systemctl daemon-reload
        }
        run "Removing Dynamic power (tern-powerd)" powerd_remove
    fi
    echo
    card "Tern is uninstalled" "$([ "$keep" = 1 ] && echo "Your settings are still in ${conf_dir/#$HOME/\~}/tern." || echo "Your Tern settings are gone too.")" \
        "Thanks for trying it."
    exit 0
fi
if [ "$reinstall" = 1 ]; then
    section "Reinstall Tern"
    note "Tern's code, build and settings (${conf_dir/#$HOME/\~}/tern) are deleted first."
    note "The niri it built stays, so it needn't build again."
    echo
    ask "Delete them and install Tern fresh?" n || die "Stopped: nothing was changed."
    run "Removing the old Tern" remove_tern 0 1
fi

# ============================================================================================
# Check this computer
# ============================================================================================
section "Checking this computer"

# Needed: niri (the compositor), Rust (to build), git, and the libraries Tern builds against.
# Recommended: what the bar, menus and settings use (sound, network, Bluetooth, battery...).
# Each entry is "command:arch-package".
need=(niri:niri cargo:rust git:git cc:base-devel pkg-config:pkgconf)
want=(
    pactl:pipewire-pulse wpctl:wireplumber nmcli:networkmanager nm-connection-editor:network-manager-applet
    bluetoothctl:bluez-utils /usr/lib/bluetooth/bluetoothd:bluez upower:upower playerctl:playerctl
    fd:fd notify-send:libnotify xdg-open:xdg-utils curl:curl alacritty:alacritty flatpak:flatpak
    udisksctl:udisks2 wlsunset:wlsunset checkupdates:pacman-contrib
)
# The COSMIC apps: System76's file manager, editor, terminal and so on, which suit Tern well.
# Only the apps: not the COSMIC desktop (its panel, compositor or session), and not
# cosmic-screenshot, which brings COSMIC's desktop portal along. Not COSMIC Store either: apps
# come from Flathub through Bazaar (below).
cosmic_apps=(cosmic-files cosmic-text-editor cosmic-terminal cosmic-player cosmic-viewer cosmic-monitor)

PACMAN=0
have pacman && PACMAN=1
# rustup installs cargo outside PATH until a new shell starts
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"

missing_need=()
missing_want=()
for e in "${need[@]}"; do have "${e%%:*}" || missing_need+=("$e"); done
for e in "${want[@]}"; do have "${e%%:*}" || missing_want+=("$e"); done
missing_cosmic=()
for p in "${cosmic_apps[@]}"; do
    if [ "$PACMAN" = 1 ]; then pacman -Q "$p" >/dev/null 2>&1 || missing_cosmic+=("$p"); else missing_cosmic+=("$p"); fi
done

if [ ${#missing_need[@]} = 0 ]; then
    ok "$(niri --version 2>/dev/null | head -1), $(cargo --version | cut -d' ' -f1-2) and the build tools"
else
    todo "To build Tern: ${missing_need[*]%%:*}"
fi
if [ ${#missing_want[@]} = 0 ]; then
    ok "Sound, network, Bluetooth and the other helpers the bar uses"
else
    todo "Helpers the bar uses: ${missing_want[*]%%:*}"
fi
if [ "$PACMAN" = 0 ]; then
    if [ ${#missing_need[@]} -gt 0 ] || [ ${#missing_want[@]} -gt 0 ]; then
        warn "This isn't Arch, so install those with your package manager. On Debian/Ubuntu the build"
        warn "also needs: libpam0g-dev libxkbcommon-dev libwayland-dev libfontconfig-dev pkg-config build-essential"
        warn "Rust comes from https://rustup.rs if your distribution's is old."
    fi
    [ ${#missing_need[@]} = 0 ] || die "Still missing ${missing_need[*]%%:*}: install them and run this again."
fi

# Graphics drivers. A minimal Arch install has none, so niri (and the login screen) have nothing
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
missing_gpu=()
gpu_units=()
nvidia_old=0
gpu_names=()
if [ "$PACMAN" = 1 ]; then
    gpu_pkgs=()
    nvidia=0
    while read -r vendor device; do
        case "$vendor" in
        0x8086) gpu_pkgs+=(mesa vulkan-intel intel-media-driver) gpu_names+=(Intel) ;;
        0x1002) gpu_pkgs+=(mesa vulkan-radeon) gpu_names+=(AMD) ;;
        0x10de)
            gpu_names+=(NVIDIA)
            if ((device >= 0x1e00)); then
                nvidia=1
            else
                nvidia_old=1
                gpu_pkgs+=(mesa vulkan-nouveau)
            fi
            ;;
        *) gpu_pkgs+=(mesa) gpu_names+=(virtual) ;; # virtual machines and the rest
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
            enabled "$u.service" || gpu_units+=("$u.service")
        done
    fi
    for p in $(printf '%s\n' "${gpu_pkgs[@]}" | sort -u); do
        pacman -Q "$p" >/dev/null 2>&1 || missing_gpu+=("$p")
    done
    gpu_label="$(printf '%s\n' "${gpu_names[@]}" | sort -u | xargs | sed 's/ / and /g')"
    if [ ${#missing_gpu[@]} -gt 0 ] || [ ${#gpu_units[@]} -gt 0 ]; then
        todo "Graphics drivers for $gpu_label graphics"
    elif [ ${#gpu_names[@]} -gt 0 ]; then
        ok "Graphics drivers for $gpu_label graphics"
    fi
    if [ "$nvidia_old" = 1 ]; then
        warn "This NVIDIA card (GTX 10 series or older) isn't supported by Arch's NVIDIA driver, so it"
        warn "uses the open nouveau driver. For NVIDIA's own, install nvidia-580xx-dkms from the AUR."
    fi
fi

# Where the code comes from: run from a copy of it, use it; piped from curl, TERN_DIR.
here="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd || true)"
if [ -n "$here" ] && [ -x "$here/bin/tern" ] && [ -f "$here/Cargo.toml" ]; then
    src="$here"
    ok "Tern's code in ${src/#$HOME/\~}"
elif [ -d "$TERN_DIR/.git" ]; then
    src="$TERN_DIR"
    ok "Tern is installed: this updates it"
else
    src="$TERN_DIR"
    todo "Tern itself"
fi

# The latest niri: live window previews in the overview and switcher need window capture,
# which niri's main branch has and the released niri doesn't yet.
niri_src="${NIRI_SRC:-}"
if [ -z "$niri_src" ]; then
    niri_src="$HOME/Projects/niri"
    [ -d "$niri_src" ] || niri_src="${XDG_DATA_HOME:-$HOME/.local/share}/tern/niri"
fi
niri_tern="$HOME/.local/bin/niri-tern"
if [ -x "$niri_tern" ]; then
    ok "The latest niri, built for Tern"
else
    todo "The latest niri, for live window previews"
fi

# The login screen entry, and a launcher for tern-session where login screens look for programs
# (they usually don't search ~/.local/bin). The launcher is root's own small file, not a link to
# yours: an older install's link is replaced. (Compared with the code once it's downloaded.)
session_file=/usr/share/wayland-sessions/tern.desktop
launcher=/usr/local/bin/tern-session
portal_file=/usr/share/xdg-desktop-portal/portals/tern.portal
# fingerprint readers can stop answering if the computer sleeps while one is in use
sleep_hook=/usr/lib/systemd/system-sleep/tern-fprintd
session_current() {
    cmp -s "$src/session/tern.desktop" "$session_file" 2>/dev/null &&
        [ ! -L "$launcher" ] && cmp -s "$src/session/tern-session-launcher" "$launcher" 2>/dev/null &&
        cmp -s "$src/session/tern.portal" "$portal_file" 2>/dev/null &&
        cmp -s "$src/session/tern-fprintd-sleep" "$sleep_hook" 2>/dev/null
}
session_needed=1
if [ -f "$src/session/tern.desktop" ] && session_current; then
    session_needed=0
    ok "Tern is on the login screen"
fi

# A login screen: Tern's own (tern-greeter, in a bare niri, for greetd). It lists Tern from the
# session file above. Fingerprint login goes through its PAM file: touch the sensor, or type the
# password (it goes in once the reader stops waiting). A minimal install has no login screen
# (display manager), so it's set up by default. Another one that's already set up (GDM, SDDM,
# greetd with ReGreet…) is offered to be switched, off unless ticked: 'tern greeter remove' puts
# it back. Tern's, already set up, is updated with the rest.
dm_link=/etc/systemd/system/display-manager.service
dm_name=""
[ -e "$dm_link" ] && dm_name=$(basename "$(readlink -f "$dm_link")" .service)
greeter_offer=0 # 1: there's none, 2: switch from another, 3: Tern's, to update
if [ "$dm_name" = greetd ] && [ -x /usr/local/bin/tern-greeter ] && [ -f /etc/greetd/tern/niri.kdl ]; then
    greeter_offer=3
    ok "Login screen: Tern's"
elif [ -n "$dm_name" ]; then
    if [ "$dm_name" = greetd ]; then # name its greeter: ReGreet, tuigreet…
        # (config.toml may be readable only by root: then it says just greetd)
        g=$(sed -n 's/^ *command *= *"\(.*\)"/\1/p' /etc/greetd/config.toml 2>/dev/null | grep -oE '[^ /]*greet[^ ]*' | head -1) || true
        [ -n "$g" ] && dm_name="greetd with $g"
    fi
    ok "Login screen: $dm_name"
    [ "$PACMAN" = 1 ] && greeter_offer=2
elif [ "$PACMAN" = 1 ]; then
    greeter_offer=1
    todo "A login screen: there's none, only a text console at boot"
else
    warn "No login screen (display manager) is set up. Install and enable one (greetd, GDM, SDDM...)"
    warn "to log in to Tern, or start it from the console with:  tern-session"
fi

# A keyring: where apps keep saved passwords and tokens (browsers, mail, Git credentials, Wi-Fi
# secrets), encrypted with your login password. GNOME Keyring, which needs none of GNOME: it starts
# when an app first asks. Its PAM module unlocks it with the password you log in with, so apps
# don't ask for it again, and changes its password along with yours. Without that, the first app
# to want a secret asks for your password in a window of its own. Checked in the login screen's
# PAM file, the console's (/etc/pam.d/login) and passwd's.
keyring_pam_file() { # the PAM file of a login screen's service name
    case "$1" in
    gdm) echo /etc/pam.d/gdm-password ;;
    greetd) [ "$greeter_offer" = 3 ] && echo /etc/pam.d/tern-greeter || echo /etc/pam.d/greetd ;;
    *) echo "/etc/pam.d/$1" ;;
    esac
}
keyring_has() { grep -Eqs "^[[:space:]]*-?$2[[:space:]].*pam_gnome_keyring" "$1"; } # FILE TYPE
keyring_logins=(/etc/pam.d/login)
[ -e "$dm_link" ] && keyring_logins+=("$(keyring_pam_file "$(basename "$(readlink -f "$dm_link")" .service)")")
keyring_missing=()
[ "$PACMAN" = 1 ] && ! pacman -Q gnome-keyring >/dev/null 2>&1 && keyring_missing+=("install it")
for f in "${keyring_logins[@]}"; do
    [ -f "$f" ] || continue
    if ! keyring_has "$f" auth || ! keyring_has "$f" session; then
        keyring_missing+=("unlock it at login")
        break
    fi
done
keyring_has /etc/pam.d/passwd password || keyring_missing+=("follow password changes")
keyring_offer=0
if [ ${#keyring_missing[@]} = 0 ]; then
    ok "Keyring: GNOME Keyring, unlocked when you log in"
elif [ "$PACMAN" = 1 ]; then
    keyring_offer=1
    todo "A keyring for saved passwords, unlocked when you log in"
else
    warn "Saved passwords: install GNOME Keyring and add pam_gnome_keyring to your login screen's PAM file"
fi

# Network and Bluetooth: the bar's menus need NetworkManager and bluetoothd running, which
# installing them doesn't do. (Worked out in full after the packages are in.)
bt_hw=0
[ -n "$(ls -A /sys/class/bluetooth 2>/dev/null)" ] && bt_hw=1
services_offer=0
if ! enabled NetworkManager.service ||
    { [ "$bt_hw" = 1 ] && ! enabled bluetooth.service; }; then
    services_offer=1
    todo "Network$([ "$bt_hw" = 1 ] && echo ' and Bluetooth') services, for the bar's menus"
else
    ok "NetworkManager$([ "$bt_hw" = 1 ] && echo ' and Bluetooth') start with the computer"
fi

# A firewall. A minimal install doesn't filter incoming connections. firewalld works with
# NetworkManager: each connection gets a zone, and the default (public) lets in replies and DHCP
# but blocks new incoming connections. A firewall that's already on is left alone.
fw_on=""
for u in firewalld ufw nftables iptables ip6tables; do
    if enabled "$u.service"; then
        fw_on="$u"
        break
    fi
done
firewall_offer=0
if [ -n "$fw_on" ]; then
    ok "Firewall: $fw_on"
elif [ "$PACMAN" = 1 ]; then
    firewall_offer=1
    todo "A firewall: nothing blocks incoming connections"
else
    warn "No firewall is turned on. Your distribution's firewall (firewalld, ufw...) is worth enabling."
fi

# Dynamic power: tern-powerd, a system service that fits the CPU (energy preference, turbo, the
# cores background work may use) to the work as it changes. It does nothing until Dynamic is
# chosen in the battery menu or Tern Settings. Already installed, tern update keeps it up to date.
powerd_offer=0
if [ -x /usr/local/bin/tern-powerd ] && [ -f /etc/systemd/system/tern-powerd.service ]; then
    ok "Dynamic power: tern-powerd"
elif have systemctl && [ -d /sys/devices/system/cpu/cpufreq ]; then
    powerd_offer=1
    todo "Dynamic power, which fits the processor to the work as it changes"
fi

# Flatpak with Flathub, system-wide, and Bazaar, a Flathub app store.
flathub_url="https://dl.flathub.org/repo/flathub.flatpakrepo"
bazaar_id="io.github.kolunmi.Bazaar"
flathub_offer=1
if have flatpak && flatpak remotes --system --columns=name 2>/dev/null | grep -qx flathub &&
    flatpak info --system "$bazaar_id" >/dev/null 2>&1; then
    flathub_offer=0
    ok "Flathub and the Bazaar app store"
else
    todo "Flathub and the Bazaar app store"
fi

# More fonts for the Theme page's pickers (text, then numbers), and cursor themes: the
# repositories' own, and more from their makers on GitHub (tern cursors downloads those).
look_fonts=(
    inter-font ttf-fira-sans ttf-roboto ttf-ubuntu-font-family adobe-source-sans-fonts cantarell-fonts
    ttf-opensans ttf-lato ttf-atkinson-hyperlegible ttf-overpass noto-fonts noto-fonts-emoji ttf-dejavu
    ttf-liberation ttf-jetbrains-mono ttf-fira-code ttf-roboto-mono ttf-cascadia-code
    adobe-source-code-pro-fonts ttf-hack ttf-inconsolata ttf-anonymous-pro
)
look_cursors=(
    adwaita-cursors breeze-cursors capitaine-cursors oxygen-cursors xcursor-comix xcursor-themes
    xcursor-vanilla-dmz xcursor-vanilla-dmz-aa
)
missing_looks=()
looks_offer=0
if [ "$PACMAN" = 1 ]; then
    for p in "${look_fonts[@]}" "${look_cursors[@]}"; do
        pacman -Q "$p" >/dev/null 2>&1 || missing_looks+=("$p")
    done
    # the first set 'tern cursors' fetches, standing for the rest
    looks_dl=0
    [ -d "${XDG_DATA_HOME:-$HOME/.local/share}/icons/Bibata-Modern-Classic/cursors" ] || looks_dl=1
    if [ ${#missing_looks[@]} -gt 0 ] || [ "$looks_dl" = 1 ]; then
        looks_offer=1
        todo "More fonts and cursor themes"
    else
        ok "Extra fonts and cursor themes"
    fi
fi

# ============================================================================================
# The plan: one checklist
# ============================================================================================
CL_KEY=() CL_LABEL=() CL_DETAIL=() CL_ON=() CL_LOCK=()
plan_add() { CL_KEY+=("$1") CL_LABEL+=("$2") CL_DETAIL+=("$3") CL_ON+=("$4") CL_LOCK+=("${5:-0}"); }
chosen() {
    local i
    for i in "${!CL_KEY[@]}"; do
        if [ "${CL_KEY[$i]}" = "$1" ]; then [ "${CL_ON[$i]}" = 1 ] && return 0 || return 1; fi
    done
    return 1
}
# The starting choice: what the environment says, else on when there's someone to ask (as each
# question's default was yes) and off when there isn't (each question then answered no).
default_on() {
    if [ -n "${1:-}" ]; then
        [ "$1" = 1 ] && echo 1 || echo 0
    elif [ "${TERN_YES:-0}" = 1 ] || [ "$INTERACTIVE" = 1 ]; then echo 1; else echo 0; fi
}

if [ -d "$src/.git" ] || [ "$src" = "$here" ]; then
    plan_add tern "Tern Desktop" "update and rebuild it in ~/.local" 1 1
else
    plan_add tern "Tern Desktop" "download and build it into ~/.local" 1 1
fi
if [ ${#missing_need[@]} -gt 0 ]; then
    plan_add need "Build tools" "${missing_need[*]#*:}" 1 1
fi
if [ "$PACMAN" = 1 ] && [ ${#missing_want[@]} -gt 0 ]; then
    plan_add want "Sound, network and the rest" "${missing_want[*]#*:}" "$(default_on)"
fi
if [ "$PACMAN" = 1 ]; then
    if [ ${#missing_cosmic[@]} -gt 0 ]; then
        # updating a Tern installed without them: they were turned down then, so start off
        cosmic_on=$(default_on "${TERN_COSMIC:-}")
        [ -z "${TERN_COSMIC:-}" ] && [ -x "$HOME/.local/bin/tern-shell" ] && cosmic_on=0
        plan_add cosmic "COSMIC apps" "Files, Text Editor, Terminal, Player, Viewer, Monitor (as your defaults)" "$cosmic_on"
    else
        plan_add cosmic "COSMIC apps" "installed: Tern uses COSMIC Terminal" "$(default_on "${TERN_COSMIC:-}")"
    fi
fi
if [ ${#missing_gpu[@]} -gt 0 ] || [ ${#gpu_units[@]} -gt 0 ]; then
    plan_add gpu "Graphics drivers" "${missing_gpu[*]}${gpu_units[*]:+ (and ${#gpu_units[@]} services)}" "$(default_on)"
fi
if [ -x "$niri_tern" ]; then
    plan_add niri "Latest niri" "keep it up to date for live window previews" "$(default_on "${TERN_NIRI:-1}")"
else
    plan_add niri "Latest niri" "live window previews in the overview (about 10 minutes)" "$(default_on "${TERN_NIRI:-}")"
fi
if [ "$session_needed" = 1 ]; then
    plan_add session "Tern on the login screen" "its session entry and app permission prompts" "$(default_on)"
fi
case "$greeter_offer" in
1) plan_add greeter "Login screen" "Tern's, with fingerprint login (greetd)" "$(default_on "${TERN_GREETER:-${TERN_GDM:-}}")" ;;
2) plan_add greeter "Tern's login screen" "in place of $dm_name ('tern greeter remove' puts it back)" "$(default_on "${TERN_GREETER:-0}")" ;;
3) plan_add greeter "Tern's login screen" "update it with the rest" "$(default_on "${TERN_GREETER:-}")" ;;
esac
if [ "$keyring_offer" = 1 ]; then
    keyring_detail="GNOME Keyring for saved passwords: $(printf '%s\n' "${keyring_missing[@]}" | paste -sd, | sed 's/,/, /g')"
    plan_add keyring "Keyring" "$keyring_detail" "$(default_on "${TERN_KEYRING:-1}")"
fi
if [ "$services_offer" = 1 ]; then
    plan_add services "Network$([ "$bt_hw" = 1 ] && echo ' and Bluetooth')" "start them with the computer (from the next boot)" "$(default_on)"
fi
if [ "$firewall_offer" = 1 ]; then
    plan_add firewall "Firewall" "firewalld: blocks incoming connections (from the next boot)" "$(default_on "${TERN_FIREWALL:-}")"
fi
if [ "$powerd_offer" = 1 ]; then
    plan_add powerd "Dynamic power" "a power profile that fits the processor to the work (tern-powerd, a system service)" "$(default_on "${TERN_POWERD:-}")"
fi
if [ "$looks_offer" = 1 ]; then
    plan_add looks "Fonts and cursors" "${#look_fonts[@]} font families, and about 40 cursor themes (Bibata, phinger, Catppuccin...)" "$(default_on "${TERN_LOOKS:-}")"
fi
if [ "$flathub_offer" = 1 ]; then
    plan_add flathub "Flathub and Bazaar" "apps from Flathub, with an app store to browse them" 1
fi

plan_summary() {
    local i w=0 avail detail
    for i in "${!CL_KEY[@]}"; do [ ${#CL_LABEL[$i]} -gt "$w" ] && w=${#CL_LABEL[$i]}; done
    avail=$(($(cols) - w - 8))
    for i in "${!CL_KEY[@]}"; do
        detail=${CL_DETAIL[$i]}
        [ "$avail" -gt 10 ] && [ ${#detail} -gt "$avail" ] && detail="${detail:0:$((avail - 1))}$G_ELL"
        if [ "${CL_ON[$i]}" = 1 ]; then
            printf '   %s%s%s %s  %s%s%s\n' "$OKC" "$G_OK" "$RST" "$(pad "${CL_LABEL[$i]}" "$w")" "$DIM" "$detail" "$RST"
        else
            printf '   %s%s %s  skipped%s\n' "$DIM" "$G_SKIP" "$(pad "${CL_LABEL[$i]}" "$w")" "$RST"
        fi
    done
}
checklist() {
    local n=${#CL_KEY[@]} sel=0 i w=0 drawn=0 mark cur label detail avail
    if [ "${TERN_YES:-0}" = 1 ] || [ "$INTERACTIVE" != 1 ]; then
        plan_summary
        return
    fi
    if [ "$FANCY" != 1 ]; then
        for i in "${!CL_KEY[@]}"; do
            [ "${CL_LOCK[$i]}" = 1 ] && continue
            if ask "${CL_LABEL[$i]} (${CL_DETAIL[$i]})?" "$([ "${CL_ON[$i]}" = 1 ] && echo y || echo n)"; then
                CL_ON[$i]=1
            else
                CL_ON[$i]=0
            fi
        done
        return
    fi
    for i in "${!CL_KEY[@]}"; do [ ${#CL_LABEL[$i]} -gt "$w" ] && w=${#CL_LABEL[$i]}; done
    printf '   %sUp/Down to move, Space to turn on or off, Enter to start, q to quit%s\n\n' "$DIM" "$RST"
    printf '%s' "$HIDE"
    while :; do
        [ "$drawn" = 1 ] && printf '\r\033[%dA' "$n"
        for i in "${!CL_KEY[@]}"; do
            if [ "${CL_LOCK[$i]}" = 1 ]; then
                mark="$DIM$G_ON$RST"
            elif [ "${CL_ON[$i]}" = 1 ]; then
                mark="$ACC$G_ON$RST"
            else
                mark="$DIM$G_OFF$RST"
            fi
            [ "$i" = "$sel" ] && cur="$ACC$G_ARROW$RST" || cur=" "
            if [ "${CL_ON[$i]}" = 1 ]; then label="$BOLD$(pad "${CL_LABEL[$i]}" "$w")$RST"; else label="$DIM$(pad "${CL_LABEL[$i]}" "$w")$RST"; fi
            detail=${CL_DETAIL[$i]}
            [ "${CL_LOCK[$i]}" = 1 ] && detail="$detail (needed)"
            avail=$(($(cols) - w - ${#G_ON} - 10))
            [ "$avail" -lt 0 ] && avail=0
            [ ${#detail} -gt "$avail" ] && detail="${detail:0:$((avail > 1 ? avail - 1 : 0))}$G_ELL"
            printf '\r\033[K   %s %s %s  %s%s%s\n' "$cur" "$mark" "$label" "$DIM" "$detail" "$RST"
        done
        drawn=1
        read_key
        case "$KEY" in
        up | k) sel=$(((sel - 1 + n) % n)) ;;
        down | j | tab) sel=$(((sel + 1) % n)) ;;
        space | x | right | left)
            [ "${CL_LOCK[$sel]}" = 1 ] || CL_ON[$sel]=$((1 - CL_ON[sel]))
            ;;
        enter) break ;;
        q | esc) printf '%s\n' "$SHOW" && die "Stopped: nothing was changed." ;;
        esac
    done
    printf '%s\r\033[%dA\033[J' "$SHOW" $((n + 2))
    plan_summary
}

section "What to set up"
checklist

cosmic=0
chosen cosmic && cosmic=1
if [ "$cosmic" = 1 ]; then
    # COSMIC Terminal stands in for Alacritty, Tern's terminal otherwise
    want=("${want[@]/alacritty:alacritty/}")
fi

# ============================================================================================
# Install
# ============================================================================================
section "Installing"
sudo_start

# Set later: whether a reboot is needed to finish (new graphics driver, login screen, services).
reboot=0
pacman_s() { sudo pacman -S --needed --noconfirm "$@"; }
# Turn system services on or off for the next boot by writing this system's unit links
# directly. Plain systemctl may ask a running systemd instead, and inside the new system on the
# Arch USB that's the USB's, so the change would never reach the new system.
sys_units() { sudo systemctl --root=/ "$@"; }

# --- packages ---
pkgs=()
for e in "${missing_need[@]}"; do pkgs+=("${e#*:}"); done
if chosen want; then
    for e in "${missing_want[@]}"; do
        [ "$cosmic" = 1 ] && [ "$e" = alacritty:alacritty ] && continue
        pkgs+=("${e#*:}")
    done
fi
[ "$cosmic" = 1 ] && pkgs+=("${missing_cosmic[@]}")
if [ "$PACMAN" = 1 ] && [ ${#pkgs[@]} -gt 0 ]; then
    run "Installing ${#pkgs[@]} packages" pacman_s "${pkgs[@]}"
fi
for e in "${need[@]}"; do
    have "${e%%:*}" || die "Still missing ${e%%:*}: install it and run this again."
done

# --- graphics drivers ---
if chosen gpu; then
    gpu_install() {
        [ ${#missing_gpu[@]} -gt 0 ] && pacman_s "${missing_gpu[@]}"
        [ ${#gpu_units[@]} -gt 0 ] && sys_units enable "${gpu_units[@]}"
        return 0
    }
    run "Installing graphics drivers" gpu_install
    reboot=1
elif [ ${#missing_gpu[@]} -gt 0 ]; then
    warn "Skipped graphics drivers: without them, Tern may not start."
fi

# --- Flatpak, Flathub and Bazaar ---
# Apps come from Flathub, system-wide (for every account), browsed and installed with Bazaar,
# a Flathub app store. Both are only added when missing, so a run to update changes nothing.
if chosen flathub; then
    if ! have flatpak; then
        warn "Flatpak isn't installed, so Flathub and the Bazaar app store were skipped."
    else
        if ! flatpak remotes --system --columns=name 2>/dev/null | grep -qx flathub; then
            try "Adding Flathub" sudo flatpak remote-add --system --if-not-exists flathub "$flathub_url"
            [ "$RC" = 0 ] || warn "Add it later with: sudo flatpak remote-add --if-not-exists flathub $flathub_url"
        fi
        if ! flatpak info --system "$bazaar_id" >/dev/null 2>&1; then
            try "Installing the Bazaar app store" sudo flatpak install --system --noninteractive -y flathub "$bazaar_id"
            [ "$RC" = 0 ] || warn "Install it later with: flatpak install flathub $bazaar_id"
        fi
    fi
fi

# --- the code ---
if [ "$src" = "$here" ]; then
    :
elif [ -d "$src/.git" ]; then
    run "Updating Tern's code" git -C "$src" pull --ff-only
else
    mkdir -p "$(dirname "$src")"
    run "Downloading Tern" git clone --depth 1 "$REPO_URL" "$src"
fi

# --- build and install ---
run "Building Tern (a few minutes the first time)" "$src/bin/tern" update --force

# --- fonts and cursor themes ---
if chosen looks; then
    if [ ${#missing_looks[@]} -gt 0 ]; then
        try "Installing ${#missing_looks[@]} font and cursor packages" pacman_s "${missing_looks[@]}"
        [ "$RC" = 0 ] || warn "Install them later with: sudo pacman -S ${missing_looks[*]}"
    fi
    try "Downloading more cursor themes" "$src/bin/tern" cursors
    [ "$RC" = 0 ] || warn "Some cursor themes didn't download. Try again later with: tern cursors"
fi

# --- the latest niri ---
# Built into ~/.local/bin/niri-tern for the Tern session only; the system's niri stays for
# everything else. Run again, this pulls niri's latest and rebuilds when it changed.
# ~/Projects/niri, if you have one, is used as it is.
if chosen niri; then
    rebuild=0
    if [ -d "$niri_src/.git" ]; then
        before=$(git -C "$niri_src" rev-parse HEAD)
        if [ "$niri_src" != "$HOME/Projects/niri" ]; then
            try "Updating niri's code" git -C "$niri_src" pull --ff-only
            [ "$RC" = 0 ] || warn "Couldn't update niri's code; building what's there"
        fi
        [ "$(git -C "$niri_src" rev-parse HEAD)" != "$before" ] && rebuild=1
    else
        run "Downloading niri" git clone --depth 1 https://github.com/niri-wm/niri.git "$niri_src"
        rebuild=1
    fi
    [ -x "$niri_tern" ] || rebuild=1
    if [ "$rebuild" = 1 ]; then
        # PipeWire's Rust bindings are generated with libclang
        if ! ldconfig -p 2>/dev/null | grep 'libclang\.so' >/dev/null && [ "$PACMAN" = 1 ]; then
            run "Installing clang, which niri's build needs" pacman_s clang
        fi
        try "Building niri (about 10 minutes)" env NIRI_SRC="$niri_src" "$src/bin/tern" niri
        [ "$RC" = 0 ] || warn "Tern keeps the system's niri (app icons in the overview, not window previews)."
    else
        ok "niri for Tern is up to date  $DIM$("$niri_tern" --version 2>/dev/null)$RST"
    fi
fi

# --- Dynamic power ---
if chosen powerd; then
    try "Setting up Dynamic power (tern-powerd)" "$src/bin/tern" powerd install
    [ "$RC" = 0 ] || warn "Set it up later with:  tern powerd install"
fi

# --- Tern on the login screen ---
if chosen session && ! session_current; then
    session_install() {
        sudo install -Dm644 "$src/session/tern.desktop" "$session_file"
        sudo rm -f "$launcher" # an older install's link, which install would write through
        sudo install -Dm755 "$src/session/tern-session-launcher" "$launcher"
        sudo install -Dm644 "$src/session/tern.portal" "$portal_file"
        sudo install -Dm755 "$src/session/tern-fprintd-sleep" "$sleep_hook"
        "$HOME/.local/bin/tern-settings" --privacy-prompts on || true
    }
    run "Putting Tern on the login screen" session_install
elif ! session_current; then
    warn "Skipped: Tern isn't on the login screen. Run this again to add it."
fi

# --- a login screen ---
greeter=0
if chosen greeter; then
    # greeter=1: set up just now (not only updated), for the keyring and what to do next
    [ "$greeter_offer" = 3 ] || greeter=1
    greeter_pkgs=(greetd fprintd)
    # the login screen needs at least one font; a minimal install may have none.
    [ -n "$(fc-list 2>/dev/null | head -1)" ] || greeter_pkgs+=(noto-fonts)
    greeter_install() {
        pacman_s "${greeter_pkgs[@]}"
        # builds it, then session/tern-greeter-setup installs it as root, turns off any other
        # login screen and starts greetd at boot
        "$src/bin/tern" greeter install
        # make sure: a login screen that silently isn't there leaves you at a text console
        sudo grep -qs tern-greeter /etc/greetd/config.toml && [ -x /usr/local/bin/tern-greeter ] || {
            echo "greetd isn't set to show Tern's login screen"
            exit 1
        }
        enabled greetd.service && [ "$(basename "$(readlink -f /etc/systemd/system/display-manager.service)")" = greetd.service ] || {
            echo "greetd isn't set to start at boot"
            exit 1
        }
    }
    case "$greeter_offer" in
    3) run "Updating Tern's login screen" greeter_install ;;
    2)
        run "Switching from $dm_name to Tern's login screen" greeter_install
        reboot=1
        ;;
    *)
        run "Setting up Tern's login screen" greeter_install
        reboot=1
        ;;
    esac
elif [ "$greeter_offer" = 1 ]; then
    warn "Skipped the login screen: start Tern from the console with:  tern-session"
fi

# --- network and Bluetooth ---
# Other network tools (often set up by a minimal install) would fight NetworkManager over the
# connection, so they're turned off, from the next boot only, so the connection this installer
# is using stays up.
if chosen services; then
    enable_units=()
    disable_units=()
    if have nmcli && ! enabled NetworkManager.service; then
        enable_units+=(NetworkManager.service)
        for u in systemd-networkd.service iwd.service dhcpcd.service; do
            enabled "$u" && disable_units+=("$u")
        done
    fi
    if [ -f /usr/lib/systemd/system/bluetooth.service ] && [ "$bt_hw" = 1 ] &&
        ! enabled bluetooth.service; then
        enable_units+=(bluetooth.service)
    fi
    if [ ${#enable_units[@]} -gt 0 ]; then
        services_install() {
            sys_units enable "${enable_units[@]}"
            # competing network tools: off if they can be, but not worth stopping for
            if [ ${#disable_units[@]} -gt 0 ]; then sys_units disable "${disable_units[@]}" || true; fi
        }
        units_text=$(printf '%s\n' "${enable_units[@]%.service}" | sed 's/^bluetooth$/Bluetooth/' | paste -sd, | sed 's/,/ and /')
        try "Starting $units_text with the computer" services_install
        [ "$RC" = 0 ] || warn "Turn them on later with: sudo systemctl enable ${enable_units[*]}"
        if [ ${#disable_units[@]} -gt 0 ]; then
            note "${disable_units[*]%.service} turned off (it would fight NetworkManager): join Wi-Fi"
            note "again from the bar after the reboot. Wired connections just work."
        fi
        reboot=1
    fi
elif [ "$services_offer" = 1 ]; then
    warn "Skipped: the bar's network and Bluetooth menus won't work until those services run."
fi

# --- a firewall ---
# Like the services above, it starts from the next boot, so it can't cut off the connection this
# installer is using.
if chosen firewall; then
    firewall_install() {
        pacman -Q firewalld >/dev/null 2>&1 || pacman_s firewalld
        sys_units enable firewalld.service
    }
    try "Turning on the firewall" firewall_install
    [ "$RC" = 0 ] || warn "Turn it on later with: sudo pacman -S firewalld && sudo systemctl enable firewalld"
    reboot=1
fi

# --- a keyring ---
# After the login screen, so one set up just now gets it too. Each line goes at the end of
# its kind (auth, session, password), after the includes: optional, so a keyring that can't be
# unlocked never stops a login. Lines already there (Arch's GDM, SDDM and LightDM files have
# them) are left as they are.
if chosen keyring; then
    pam_add() { # pam_add FILE TYPE [ARGS…]
        local f=$1 type=$2 line tmp
        shift 2
        [ -f "$f" ] || return 0
        keyring_has "$f" "$type" && return 0
        line=$(printf '%-10s %-12s %s' "$type" optional "pam_gnome_keyring.so${*:+ $*}")
        tmp=$(mktemp)
        awk -v t="$type" -v l="$line" '
            { a[NR] = $0; if ($0 ~ "^[[:space:]]*-?" t "[[:space:]]") last = NR }
            END { for (i = 1; i <= NR; i++) { print a[i]; if (i == last) print l } if (!last) print l }' "$f" >"$tmp"
        # cp onto the file keeps its owner and mode
        sudo cp "$tmp" "$f"
        rm -f "$tmp"
    }
    keyring_install() {
        pacman -Q gnome-keyring >/dev/null 2>&1 || pacman_s gnome-keyring
        local f
        [ "$greeter" = 1 ] && keyring_logins+=(/etc/pam.d/tern-greeter)
        for f in "${keyring_logins[@]}"; do
            pam_add "$f" auth
            pam_add "$f" session auto_start
        done
        pam_add /etc/pam.d/passwd password
        # it starts when an app first asks for a secret
        sys_units --global enable gnome-keyring-daemon.socket
    }
    try "Setting up the keyring" keyring_install
    if [ "$RC" = 0 ]; then
        if grep -qs pam_fprintd "${keyring_logins[@]}" || [ "$greeter" = 1 ]; then
            note "Logging in with a fingerprint can't unlock it (there's no password to unlock it"
            note "with): the first app to need a saved password asks for yours once."
        fi
    else
        warn "Set it up later: install gnome-keyring and see wiki.archlinux.org/title/GNOME/Keyring"
    fi
elif [ "$keyring_offer" = 1 ]; then
    warn "Skipped the keyring: apps keep asking for your password, or save passwords unencrypted."
fi

# --- the COSMIC apps as your defaults ---
# Set when the apps are first installed, so a later run to update keeps your own choices.
if [ "$cosmic" = 1 ] && [ ${#missing_cosmic[@]} -gt 0 ] && [ "$PACMAN" = 1 ] && have xdg-mime; then
    # The desktop entry each package installs (looked up, as the names vary).
    desktop_of() { pacman -Qlq "$1" 2>/dev/null | grep -m1 '/applications/[^/]*\.desktop$' | xargs -r basename || true; }
    set_default() {
        local app
        app=$(desktop_of "$1")
        [ -n "$app" ] || return 0
        shift
        xdg-mime default "$app" "$@"
    }
    cosmic_defaults() {
        set_default cosmic-files inode/directory
        set_default cosmic-text-editor text/plain text/markdown application/x-shellscript
        set_default cosmic-viewer image/png image/jpeg image/webp image/gif image/avif
        set_default cosmic-player video/mp4 video/x-matroska video/webm audio/mpeg audio/flac audio/ogg
        # Tern's terminal (tern-terminal, Tern Settings > Apps), unless you've chosen one
        local terms term
        terms="${XDG_CONFIG_HOME:-$HOME/.config}/xdg-terminals.list"
        term=$(desktop_of cosmic-terminal)
        if [ -n "$term" ] && ! grep -qv -e '^#' -e '^[[:space:]]*$' "$terms" 2>/dev/null; then
            echo "$term" >"$terms"
        fi
    }
    try "Making the COSMIC apps your defaults" cosmic_defaults
    [ "$RC" = 0 ] || warn "Choose your default apps later in Tern Settings."
fi

# --- ~/.local/bin on PATH ---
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

# ============================================================================================
# Done
# ============================================================================================
echo
next=()
if [ "$greeter" = 1 ]; then
    next+=("For fingerprint login, enroll a finger first:" "    fprintd-enroll"
        "Restart, choose \"Tern\" on the login screen and log in.")
elif [ "$reboot" = 1 ]; then
    next+=("Restart, choose \"Tern\" on the login screen and log in.")
elif systemctl --user -q is-active tern.service 2>/dev/null; then
    next+=("You're in Tern: it has restarted with the update.")
else
    next+=("Log out, choose \"Tern\" on the login screen and log in.")
fi
next+=("" "Super+Tab or tap Super     the overview"
    "Super+Space                search"
    "Super+,                    Tern Settings"
    "" "Update any time with  tern pull  (or run this again).")
if [ "${TERN_SUBRUN:-0}" = 1 ] && [ "${TERN_IN_NEW_SYSTEM:-0}" = 1 ]; then
    ok "Tern is installed  $DIM$(elapsed $((SECONDS - STARTED)))$RST"
else
    card "Tern is installed. Done in $(elapsed $((SECONDS - STARTED)))." "${next[@]}"
fi
echo
