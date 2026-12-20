#!/bin/sh
# Install raptaboard for this user only (no root): the programs (raptaboard,
# and raptaboard-cli for its commands, such as `raptaboard-cli packs list`) in
# ~/.local/bin, the menu entry and icon in ~/.local/share. It also offers the
# Stream Deck rule (40-streamdeck.rules), the one part that needs sudo: Linux
# lets only root use a deck without it.
#   ./install.sh             install (or update)
#   ./install.sh --uninstall remove it again (settings stay in ~/.raptaboard)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/512x512/apps"
rule=/etc/udev/rules.d/40-streamdeck.rules

# Asks a yes/no question, "no" when there's no one at a terminal to answer.
ask() {
    [ -t 0 ] || return 1
    printf '%s [y/N] ' "$1"
    read -r answer || return 1
    case "$answer" in [yY]*) return 0 ;; *) return 1 ;; esac
}

# The Stream Deck rule: installed with sudo when the person agrees.
stream_deck_rule() {
    if [ -f "$rule" ] && cmp -s "$here/40-streamdeck.rules" "$rule"; then
        return 0
    fi
    if ask "Let raptaboard use Elgato Stream Decks? This adds $rule, with sudo."; then
        sudo install -m 644 "$here/40-streamdeck.rules" "$rule" &&
            sudo udevadm control --reload-rules &&
            sudo udevadm trigger --attr-match=idVendor=0fd9 &&
            sudo udevadm trigger --subsystem-match=hidraw &&
            echo "Stream Deck rule added. If raptaboard doesn't find a deck that's plugged in, plug it in again." &&
            return 0
        echo "The Stream Deck rule wasn't added."
    fi
    echo "For a Stream Deck later: sudo install -m 644 $here/40-streamdeck.rules $rule"
}

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/raptaboard" "$bin/raptaboard-cli" "$apps/raptaboard.desktop" "$icons/raptaboard.png"
    echo "raptaboard removed. Settings and images stay in ~/.raptaboard."
    if [ -f "$rule" ]; then
        if ask "Remove the Stream Deck rule too ($rule, with sudo)?"; then
            sudo rm -f "$rule" && sudo udevadm control --reload-rules || true
        else
            echo "The Stream Deck rule stays: sudo rm $rule removes it."
        fi
    fi
    exit 0
fi

mkdir -p "$bin" "$apps" "$icons"
install -m 755 "$here/raptaboard" "$bin/raptaboard"
install -m 755 "$here/raptaboard-cli" "$bin/raptaboard-cli"
install -m 644 "$here/raptaboard.png" "$icons/raptaboard.png"
sed "s|^Exec=raptaboard|Exec=$bin/raptaboard|" "$here/raptaboard.desktop" > "$apps/raptaboard.desktop"
chmod 644 "$apps/raptaboard.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" || true
echo "raptaboard installed: $bin/raptaboard (and raptaboard-cli), and in your applications menu."
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "To run it from a terminal by name, add $bin to your PATH." ;;
esac
stream_deck_rule
