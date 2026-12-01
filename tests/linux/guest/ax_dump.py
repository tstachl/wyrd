#!/usr/bin/env python3
# Dump the AT-SPI tree of one desktop app: `role | name` per node, the
# Linux counterpart of the macOS legs' `wyrd_ax`. Args: <app-substring>.
# Resolves the app through org.a11y.Bus so no bus address is hardcoded.
import os
import sys

os.environ.setdefault("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus")

import dbus  # noqa: E402


def find_app(desktop, needle):
    for i in range(desktop.childCount):
        try:
            app = desktop.getChildAtIndex(i)
            if needle in str(app.name):
                return app
        except Exception:
            continue
    return None


def main():
    import pyatspi

    needle = sys.argv[1] if len(sys.argv) > 1 else "wyrd-desktop"
    bus = dbus.SessionBus()
    registry = bus.get_object("org.a11y.Bus", "/org/a11y/bus")
    addr = str(registry.GetAddress(dbus_interface="org.a11y.Bus")).split(",")[0]
    os.environ["ATSPI_BUS_ADDRESS"] = addr

    desktop = pyatspi.Registry.getDesktop(0)
    app = find_app(desktop, needle)
    if app is None:
        print("APP_NOT_FOUND " + needle)
        return 2

    out = []

    def walk(node, depth):
        if len(out) > 400 or depth > 12:
            return
        try:
            try:
                acts = node.queryAction().nActions
            except Exception:
                acts = 0
            out.append(
                "%s%s | %s actions=%d kids=%d"
                % ("  " * depth, node.getRoleName(), (node.name or "")[:80], acts, node.childCount)
            )
            for j in range(node.childCount):
                walk(node.getChildAtIndex(j), depth + 1)
        except Exception as e:
            out.append("%sERR %s" % ("  " * depth, str(e)[:100]))

    walk(app, 0)
    print("NODES=%d" % len(out))
    print("\n".join(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
