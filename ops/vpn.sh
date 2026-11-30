#!/bin/sh
# The server's private network for the team (WireGuard, docs/operations.md):
#   ops/vpn.sh setup             install WireGuard, make wg0 (10.77.0.1), open its UDP port
#   ops/vpn.sh add <name>        a config file for a team member (and a QR code with qrencode)
#   ops/vpn.sh remove <name>     their access ends at once
#   ops/vpn.sh list              who has access
# Run as root on the server. The editor listens on 10.77.0.1 only.
set -eu
dir=/etc/wireguard
net=10.77.0
port=51820
peers="$dir/peers"
cmd="${1:-}"

need_setup() { [ -f "$dir/wg0.conf" ] || { echo "run: ops/vpn.sh setup" >&2; exit 1; }; }

case "$cmd" in
setup)
    command -v wg >/dev/null 2>&1 || { apt-get update && apt-get install -y wireguard qrencode; }
    umask 077
    mkdir -p "$dir" "$peers"
    if [ ! -f "$dir/server.key" ]; then
        wg genkey > "$dir/server.key"
        wg pubkey < "$dir/server.key" > "$dir/server.pub"
    fi
    if [ ! -f "$dir/wg0.conf" ]; then
        printf '[Interface]\nAddress = %s.1/24\nListenPort = %s\nPrivateKey = %s\n' \
            "$net" "$port" "$(cat "$dir/server.key")" > "$dir/wg0.conf"
    fi
    systemctl enable --now wg-quick@wg0
    if command -v ufw >/dev/null 2>&1; then ufw allow "$port/udp"; fi
    mkdir -p /etc/game
    echo "EDITOR_ADDRESS=$net.1" > /etc/game/editor.env
    echo "VPN ready on $net.1 (UDP $port). Next: ops/vpn.sh add <name>, then systemctl enable --now game-editor"
    ;;
add)
    name="${2:?usage: vpn.sh add <name>}"
    need_setup
    case "$name" in *[!a-z0-9_-]*) echo "names are a-z 0-9 _ -" >&2; exit 1 ;; esac
    [ ! -f "$peers/$name.conf" ] || { echo "$name already has access" >&2; exit 1; }
    used="$(grep -h '^AllowedIPs' "$dir/wg0.conf" | sed "s#.*$net\.\([0-9]*\)/32#\1#")"
    n=2
    while echo "$used" | grep -qx "$n"; do n=$((n + 1)); done
    [ "$n" -lt 255 ] || { echo "the network is full" >&2; exit 1; }
    umask 077
    key="$(wg genkey)"
    pub="$(echo "$key" | wg pubkey)"
    host="${VPN_HOST:-$(hostname -f)}"
    printf '\n# %s\n[Peer]\nPublicKey = %s\nAllowedIPs = %s.%s/32\n' "$name" "$pub" "$net" "$n" >> "$dir/wg0.conf"
    printf '[Interface]\nPrivateKey = %s\nAddress = %s.%s/32\n\n[Peer]\nPublicKey = %s\nEndpoint = %s:%s\nAllowedIPs = %s.0/24\nPersistentKeepalive = 25\n' \
        "$key" "$net" "$n" "$(cat "$dir/server.pub")" "$host" "$port" "$net" > "$peers/$name.conf"
    systemctl restart wg-quick@wg0
    echo "config for $name: $peers/$name.conf (import it in the WireGuard app)"
    if command -v qrencode >/dev/null 2>&1; then qrencode -t ansiutf8 < "$peers/$name.conf"; fi
    echo "then open http://$net.1:7878 with the VPN on"
    ;;
remove)
    name="${2:?usage: vpn.sh remove <name>}"
    need_setup
    [ -f "$peers/$name.conf" ] || { echo "$name has no access" >&2; exit 1; }
    # The peer block is the comment line with the name and the 3 lines after it.
    awk -v n="# $name" '$0 == n { skip = 4 } skip > 0 { skip--; next } { print }' "$dir/wg0.conf" > "$dir/wg0.conf.new"
    mv "$dir/wg0.conf.new" "$dir/wg0.conf"
    rm -f "$peers/$name.conf"
    systemctl restart wg-quick@wg0
    echo "$name no longer has access"
    ;;
list)
    need_setup
    ls "$peers" 2>/dev/null | sed 's/\.conf$//'
    ;;
*)
    echo "usage: ops/vpn.sh setup | add <name> | remove <name> | list" >&2
    exit 2
    ;;
esac
