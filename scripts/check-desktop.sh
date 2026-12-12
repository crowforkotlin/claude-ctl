#!/usr/bin/env bash
# Run the embedded desktop build with a fresh home and synthetic configuration.
set -euo pipefail
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
app=${1:-"$repo/target/debug/claude-ctl"}
app=$(realpath -e -- "$app")
for cmd in xdotool xvfb-run dbus-run-session dbus-daemon import; do
  command -v "$cmd" >/dev/null || { printf 'Missing: %s\n' "$cmd" >&2; exit 1; }
done
# Avoid inspecting existing machine policy or project MCP files during this run.
for path in /etc/claude-code /.mcp.json /tmp/.mcp.json /.git /tmp/.git; do
  [[ ! -e "$path" && ! -L "$path" ]] || { printf 'Refusing fixture where %s exists\n' "$path" >&2; exit 1; }
done
fixture=$(mktemp -d /tmp/claude-ctl-fixture.XXXXXXXX)
printf 'Fixture and captures: %s\n' "$fixture"
registry=${ATSPI_REGISTRYD:-/usr/lib/at-spi2-registryd}
if [[ ! -x "$registry" && -x /usr/libexec/at-spi2-registryd ]]; then registry=/usr/libexec/at-spi2-registryd; fi
[[ -x "$registry" ]] || { printf 'Set ATSPI_REGISTRYD to the at-spi2-registryd executable\n' >&2; exit 1; }
mkdir -p "$fixture/home" "$fixture/config" "$fixture/project/.claude" "$fixture/other" "$fixture/captures"
mkdir -m 700 "$fixture/runtime"
# The private D-Bus also gets the fixture home and display for any activated services.
env -i PATH="$PATH" LANG=en_US.UTF-8 HOME="$fixture/home" CLAUDE_CONFIG_DIR="$fixture/config" \
  XDG_CONFIG_HOME="$fixture/home/config" XDG_DATA_HOME="$fixture/home/data" XDG_CACHE_HOME="$fixture/home/cache" \
  XDG_RUNTIME_DIR="$fixture/runtime" NO_AT_BRIDGE=0 GTK_A11Y=1 GIO_USE_VFS=local GTK_USE_PORTAL=0 \
  GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  xvfb-run -a --server-args='-screen 0 1440x900x24 -nolisten tcp' dbus-run-session -- \
  bash -euo pipefail -c '
    fixture=$1; app=$2; registry=$3; driver=$4
    printf "%s\n" '\''{"model":"sonnet","env":{"FIXTURE_TOKEN":"not-a-real-secret","ANTHROPIC_BASE_URL":"https://old.example.invalid","ANTHROPIC_AUTH_TOKEN":"fixture-old-token"},"permissions":{"allow":["Read"]}}'\'' > "$fixture/config/settings.json"
    printf "%s\n" '\''{"model":"haiku","future":{"wide":9007199254740993},"permissions":{"defaultMode":"default","deny":["Read(./.env)"]},"hooks":{"PreToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"/fixture-hook-do-not-run"}]}]}}'\'' > "$fixture/project/.claude/settings.json"
    printf "%s\n" '\''{"mcpServers":{"docs":{"type":"http","url":"https://docs.example.invalid/mcp","future":{"wide":9007199254740993}}}}'\'' > "$fixture/project/.mcp.json"
    printf '\''{"account":{"marker":"fixture-private-state"},"mcpServers":{"filesystem":{"command":"npx","args":["--fixture","arg with spaces"]}},"projects":{"%s":{"mcpServers":{"search":{"command":"uvx","args":["fixture-only"]}}}}}\n'\'' "$fixture/project" > "$fixture/config/.claude.json"
    export AT_SPI_BUS_ADDRESS="unix:path=$fixture/a11y-bus"
    bus=$(dbus-daemon --session --address="$AT_SPI_BUS_ADDRESS" --fork --print-pid)
    "$registry" > "$fixture/a11y.log" 2>&1 & registry_pid=$!
    trap '\''kill ${app_pid:-} "$registry_pid" "$bus" 2>/dev/null || true; wait 2>/dev/null || true'\'' EXIT
    cd "$fixture/project"
    "$app" > "$fixture/app.log" 2>&1 & app_pid=$!
    /usr/bin/python3 -I "$driver" "$fixture"
  ' fixture "$fixture" "$app" "$registry" "$repo/scripts/check-desktop.py" > "$fixture/desktop.log" 2>&1 || {
    printf 'Desktop check failed. See %s/{desktop,app}.log\n' "$fixture" >&2; exit 1;
  }
# The driver also writes its verified steps to a dedicated file, without fixture values.
while IFS= read -r line; do printf '%s\n' "$line"; done < "$fixture/result.txt"
