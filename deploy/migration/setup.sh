set -eu
cd "$(dirname "$0")"
release=$(pwd -P)
domain=${1:?usage: setup.sh domain owner-email [existing-proxy|standalone] [backend-port]}
email=${2:?owner-email required}
mode=${3:-existing-proxy}
port=${4:-18800}
base=/srv/marguerite
case "$release" in "$base"/releases/*) ;; *) exit 2;; esac
case "${release#"$base"/releases/}" in ''|*[!a-zA-Z0-9._-]*) exit 2;; esac
test "$(id -u)" = 0
for dir in /srv "$base" "$base/releases" "$release"; do
    test "$(stat -c %u "$dir")" = 0
    test -z "$(find "$dir" -maxdepth 0 -perm /022 -print)"
done
case "$port" in ''|*[!0-9]*) exit 2;; esac
test "$port" -ge 1024 && test "$port" -le 65535 || exit 2
ports=$port
units=site-app.service
case "$mode" in
    standalone) ports="$ports 80 443"; units="$units site-caddy.service";;
    existing-proxy) ;;
    *) exit 2;;
esac
for p in $ports; do
    listeners=$(ss -H -ltn "sport = :$p")
    if test -n "$listeners"; then printf 'TCP %s in use\n' "$p" >&2; exit 1; fi
done
for unit in $units; do
    state=$(systemctl show -p LoadState --value "$unit") || test "$state" = not-found
    test "$state" = not-found || { printf 'Existing unit: %s\n' "$unit" >&2; exit 1; }
done
test ! -e "$base/current" && test ! -L "$base/current" || exit 1
action=init
if test -e "$base/shared"; then action=configure; fi
if test "$action" = init; then
    if id marguerite >/dev/null 2>&1; then printf 'Service account already exists\n' >&2; exit 1; fi
else
    test "$(stat -c %U "$base/shared")" = marguerite
    test "$(id -u marguerite)" != 0
    test "$(id -G marguerite | wc -w)" = 1
fi
sh install.sh
.venv/bin/python prepare.py "$action" "$domain" --admin-email "$email" --port "$port"
if test "$action" = init; then
    useradd --system --user-group --no-create-home --shell /usr/sbin/nologin marguerite
    chown marguerite:marguerite "$base/shared" "$base/shared/.env" "$base/shared/uploads" "$base/shared/data" "$base/shared/data/site.db"
fi
chmod a+r Caddyfile backend.port proxy.location.conf
ln -sT "$release" "$base/current"
for unit in $units; do
    (set -C; cat "$unit" > "/etc/systemd/system/$unit")
done
systemctl daemon-reload
systemctl enable $units
printf 'Registered for next boot. Proxy configuration: %s/proxy.location.conf\n' "$release"
