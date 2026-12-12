"""Drive and capture the real WebKitGTK window using only synthetic files."""
import json
from pathlib import Path
import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

root = Path(sys.argv[1])
project = root / "project"
user = root / "config/settings.json"
shared = project / ".claude/settings.json"
local = project / ".claude/settings.local.json"
state = root / "config/.claude.json"
mcp = project / ".mcp.json"


def command(*args):
    return subprocess.check_output(args, text=True).strip()


def key(*keys):
    command("xdotool", "key", "--clearmodifiers", *keys)


def type_text(text):
    command("xdotool", "type", "--clearmodifiers", "--", text)


def walk(node):
    if node is None:
        return
    yield node
    for i in range(node.get_child_count()):
        yield from walk(node.get_child_at_index(i))


def wait_for(test, description, timeout=6):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            result = test()
            if result:
                return result
        except GLib.Error:
            # WebKit replaces accessible nodes while React mounts a new page.
            pass
        time.sleep(0.09)
    if "window" in globals():
        capture("failure")
        for node in walk(Atspi.get_desktop(0)):
            role = node.get_role_name()
            name = node.get_name()
            if name and role in {"heading", "button", "push button", "entry", "dialog", "combo box", "list item", "page tab", "toggle button", "alert"}:
                states = node.get_state_set()
                flags = [state.value_nick for state in (Atspi.StateType.SHOWING, Atspi.StateType.VISIBLE, Atspi.StateType.SENSITIVE, Atspi.StateType.FOCUSED) if states.contains(state)]
                bounds = node.get_extents(Atspi.CoordType.SCREEN) if node.get_component_iface() else None
                pos = f" @{bounds.x},{bounds.y} {bounds.width}x{bounds.height}" if bounds else ""
                print(f"{role}: {name}{pos} ({', '.join(flags)})", file=sys.stderr)
    raise AssertionError(description)


def scope(dialog):
    return match(dialog, ("dialog",))() if dialog else Atspi.get_desktop(0)


def match(label, roles=(), *, contains=False, enabled=False, dialog=None):
    def find():
        for node in walk(scope(dialog)):
            if roles and node.get_role_name() not in roles:
                continue
            name = node.get_name() or ""
            if not (label in name if contains else label == name):
                continue
            if enabled:
                states = node.get_state_set()
                if not all(states.contains(state) for state in (Atspi.StateType.SENSITIVE, Atspi.StateType.VISIBLE, Atspi.StateType.SHOWING)):
                    continue
            return node
        return None
    return find


def has(label, *roles, **options):
    return wait_for(match(label, roles, **options), f"Control not found: {label}")


def click(label, *roles, **options):
    # WebKit exposes controls before page and Collapse transitions finish.
    # The longest UI transition is 520 ms; wait it out so a leaving panel
    # cannot swallow the click.
    time.sleep(0.8)
    node = has(label, *roles, enabled=True, **options)
    bounds = node.get_extents(Atspi.CoordType.SCREEN)
    assert bounds.width > 0 and bounds.height > 0, f"No hit area: {label}"
    x, y = bounds.x + bounds.width // 2, bounds.y + bounds.height // 2
    print(f"Click {label} at {x},{y}", file=sys.stderr)
    command("xdotool", "mousemove", str(x), str(y))
    time.sleep(0.08)
    command("xdotool", "click", "1")


def replace(label, text, **options):
    click(label, "entry", "text", "password text", **options)
    key("ctrl+a")
    type_text(text)


def accessible_contents(snippet, dialog=None):
    for node in walk(scope(dialog)):
        if snippet in (node.get_name() or ""):
            return True
        text = node.get_text_iface()
        if text and snippet in (Atspi.Text.get_text(text, 0, Atspi.Text.get_character_count(text)) or ""):
            return True
    return False


def visible_text(snippet, description=None, *, dialog=None):
    wait_for(lambda: accessible_contents(snippet, dialog), description or f"Text not found: {snippet}")


def confirm_save(path, json_position):
    visible_text(str(path), dialog="Confirm save")
    visible_text(json_position, dialog="Confirm save")
    click("Save", "button", dialog="Confirm save")


def capture(label):
    command("xdotool", "mousemove", "940", "860")
    time.sleep(0.8)  # Wait for the page, dialog, or 720 ms appearance transition.
    command("import", "-window", window, str(root / "captures" / f"{label}.png"))


def passed(label):
    with (root / "result.txt").open("a") as log:
        print(label, file=log)


window = subprocess.run(
    ["xdotool", "search", "--sync", "--onlyvisible", "--name", "^Claude Console$"],
    check=True, capture_output=True, text=True, timeout=18,
).stdout.splitlines()[0]
command("xdotool", "windowfocus", "--sync", window)
geometry = command("xdotool", "getwindowgeometry", window)
assert "1440x900" in geometry, geometry
has("Overview", "heading")
visible_text("2.1.345")
capture("overview-light")

key("ctrl+k")
has("Command palette", "dialog")
type_text("MCP Servers")
key("Return")
has("MCP Servers", "heading")
visible_text("Needs approval")
visible_text("Connection status unknown")
capture("mcp-light")
click("Theme: Light", "button")
has("Theme: Dark", "button")
capture("mcp-dark")
click("Overview", "button")
has("Overview", "heading")
capture("overview-dark")
click("Theme: Dark", "button")
click("MCP Servers", "button")
has("MCP Servers", "heading")
passed("1440×900: Overview and MCP captured in light and dark; Ctrl+K navigation passed.")

before = {path: path.read_bytes() for path in [user, shared, state, mcp]}
click("docs", "button", contains=True)
has("Reveal sensitive values to edit", "button")
assert not accessible_contents("docs.example.invalid"), "MCP URL leaked before reveal"
click("Reveal sensitive values to edit", "button")
visible_text("docs.example.invalid", "Revealed MCP URL not found")
replace("URL", "https://changed.example.invalid/mcp")
click("Save", "button")
confirm_save(mcp, "mcpServers › docs")
wait_for(lambda: b"changed.example.invalid" in mcp.read_bytes(), "MCP edit did not persist")
assert json.loads(mcp.read_bytes())["mcpServers"]["docs"]["future"]["wide"] == 9007199254740993
assert all(path.read_bytes() == before[path] for path in [user, shared, state])
passed("MCP inline edit: URL masked until reveal; only the shared MCP file changed, including no change to the wide unknown value.")

click("New server", "button")
has("New server", "dialog")
capture("mcp-new-light")
replace("Name", "fixture-added")
replace("Command", "/fixture-not-an-executable")
click("Configuration scope", "combo box", "button")
key("Up", "Return")  # Options are User, Project, Local; new entries default to Local.
visible_text(str(mcp))
click("Save", "button", dialog="New server")
visible_text(str(mcp), dialog="Confirm save")
visible_text("mcpServers › fixture-added", dialog="Confirm save")
key("Escape")
wait_for(lambda: not match("Confirm save", ("dialog",))(), "Escape did not close the confirmation")
has("New server", "dialog")
assert "fixture-added" not in mcp.read_text(), "Cancel wrote a server"
click("Save", "button", dialog="New server")
has("Confirm save", "dialog")
capture("mcp-confirm-light")
confirm_save(mcp, "mcpServers › fixture-added")
wait_for(lambda: "fixture-added" in mcp.read_text(), "New scoped server did not persist")
assert all(path.read_bytes() == before[path] for path in [user, shared, state])
passed("MCP add: Escape cancelled only the top confirmation; a confirmed shared entry did not change user settings, project settings, or the state file.")

mcp_before_local = mcp.read_bytes()
expected_state = json.loads(before[state])
expected_state["projects"][str(project)]["mcpServers"]["search"]["args"] = ["fixture-updated"]
click("search stdio", "button", contains=True)
click("Reveal sensitive values to edit", "button")
replace("Arguments", '["fixture-updated"]', contains=True)
click("Save", "button")
confirm_save(state, f"projects › {project} › mcpServers › search")
wait_for(lambda: json.loads(state.read_bytes()) == expected_state, "Local MCP edit was not isolated to the selected entry")
assert mcp.read_bytes() == mcp_before_local
assert all(path.read_bytes() == before[path] for path in [user, shared])
passed("Local MCP confirmation showed the project key in the JSON position; only the selected entry in the state file changed.")

click("Settings", "button")
has("Settings", "heading")
click("Advanced JSON", "page tab", "button")
has("Reveal raw JSON", "button")
assert not accessible_contents("not-a-real-secret"), "Settings secret leaked before reveal"
click("Reveal raw JSON", "button")
visible_text("not-a-real-secret", "Raw settings JSON did not display fixture value")
click("Project", "toggle button", "button")
has("Reveal raw JSON", "button")
assert not accessible_contents("not-a-real-secret"), "User settings remained after source switch"
click("Structured settings", "page tab", "button")
replace("Search settings", "model")
replace("Default model", "opus")
click("Save", "button")
confirm_save(shared, "model")
wait_for(lambda: json.loads(shared.read_bytes())["model"] == "opus", "Scoped settings edit did not persist")
assert shared.read_bytes() == before[shared].replace(b'"model":"haiku"', b'"model":"opus"')
assert user.read_bytes() == before[user] and not local.exists()
passed("Settings: searched by key, revealed only explicitly, and saved a project setting without changing any other bytes.")

replace("Default model", "sonnet")
click("Save", "button")
has("Confirm save", "dialog")
external = shared.read_bytes().replace(b'"model":"opus"', b'"model":"external"')
shared.write_bytes(external)
confirm_save(shared, "model")
visible_text("Reload before continuing")
assert shared.read_bytes() == external
capture("settings-conflict-light")
click("Reload", "button")
visible_text("external")
local.write_text('{\n  "model": ,\n}')
click("Refresh", "button")
click("Local", "toggle button", "button")
visible_text("Invalid JSON (line 2, column")
assert local.read_text() == '{\n  "model": ,\n}'
passed("External change rejected while confirmation was open; reload saw the external value; invalid JSON reported its location without replacement.")

click("Permissions", "button")
has("Permissions", "heading")
visible_text("Read(./.env)")
click("Hooks", "button")
has("Hooks", "heading")
visible_text("PreToolUse")
assert not accessible_contents("/fixture-hook-do-not-run"), "Hook command leaked before reveal"
passed("Permissions and Hooks pages loaded the fixture rules with hook commands masked.")

click("Overview", "button")
current = {path: path.read_bytes() for path in [user, shared, local, state, mcp]}
click("Choose project folder:", "button", contains=True)
has("Open", "button", "push button", enabled=True)
click(root.name, "toggle button")  # Navigate from the project to the fixture parent.
click("other", "table cell", "table row", "label", "text", "list item")
click("Open", "button", "push button")
wait_for(match(f"Choose project folder: {root / 'other'}", ("button",)), "Native folder chooser did not switch projects", timeout=8)
assert not list((root / "other").iterdir())
assert all(path.read_bytes() == data for path, data in current.items())
passed("Native folder chooser switched the launch target without writing configuration.")

click("Providers", "button")
has("Providers", "heading")
click("New provider", "button")
has("New provider", "dialog")
replace("Profile name", "Fixture Route")
replace("Gateway base URL", "https://new.example.invalid", contains=True)
replace("Bearer Token", "fixture-new-token", contains=True)
click("Save profile", "button")
click("Save profile", "button", dialog="Confirm profile save")
wait_for(lambda: not match("Confirm profile save", ("dialog",))(), "Profile save confirmation stayed open")
has("Enable Fixture Route", "button")

route_before = user.read_bytes()
click("Enable Fixture Route", "button")
has("Confirm: Enable", "dialog")
visible_text("already exists and is not controlled by this app")
assert user.read_bytes() == route_before, "Refused enable changed user settings"
capture("provider-existing-light")

click("Replace existing fields", "button")
visible_text("Replace or adopt")
visible_text("env › ANTHROPIC_BASE_URL")
click("Enable", "button", dialog="Confirm: Enable")
wait_for(lambda: not match("Confirm: Enable", ("dialog",))(), "Enable confirmation stayed open")
visible_text("Written to file")
actual = json.loads(user.read_text())
assert actual["env"]["ANTHROPIC_BASE_URL"] == "https://new.example.invalid"
assert actual["env"]["ANTHROPIC_AUTH_TOKEN"] == "fixture-new-token"
assert actual["env"]["FIXTURE_TOKEN"] == "not-a-real-secret"
assert actual["model"] == "sonnet"
assert "fixture-old-token" not in user.read_text()
capture("provider-applied-light")

click("Disconnect", "button")
has("Confirm: Disconnect", "dialog")
click("Disconnect", "button", dialog="Confirm: Disconnect")
wait_for(lambda: not match("Confirm: Disconnect", ("dialog",))(), "Disconnect confirmation stayed open")
actual = json.loads(user.read_text())
assert "ANTHROPIC_BASE_URL" not in actual["env"]
assert "ANTHROPIC_AUTH_TOKEN" not in actual["env"]
assert actual["env"]["FIXTURE_TOKEN"] == "not-a-real-secret"
assert actual["model"] == "sonnet"
passed("Provider: default refusal left the existing user route untouched; explicit takeover previewed and replaced it, and disconnect removed only the recorded fields.")
