#!/usr/bin/env python3
# Click the first actionable node whose name contains <label> in one
# desktop app: the Linux counterpart of the macOS legs' `wyrd_click`.
# Args: <app-substring> <label> [role]. Prints true/false.
import os
import sys

os.environ.setdefault("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus")

import dbus  # noqa: E402


def main():
    import pyatspi

    needle = sys.argv[1] if len(sys.argv) > 1 else "wyrd-desktop"
    label = sys.argv[2] if len(sys.argv) > 2 else ""
    role = sys.argv[3] if len(sys.argv) > 3 else ""
    if not label:
        print("false")
        return 2

    bus = dbus.SessionBus()
    registry = bus.get_object("org.a11y.Bus", "/org/a11y/bus")
    addr = str(registry.GetAddress(dbus_interface="org.a11y.Bus")).split(",")[0]
    os.environ["ATSPI_BUS_ADDRESS"] = addr

    desktop = pyatspi.Registry.getDesktop(0)
    app = None
    for i in range(desktop.childCount):
        try:
            candidate = desktop.getChildAtIndex(i)
            if needle in str(candidate.name):
                app = candidate
                break
        except Exception:
            continue
    if app is None:
        print("false")
        return 2

    found = []

    def walk(node, depth=0):
        if found or depth > 12:
            return
        try:
            name = node.name or ""
            role_name = node.getRoleName() or ""
            # Substring on both sides: WebKitGTK reports this button's role
            # as `button` here, while other AT-SPI stacks say `push
            # button`. The leg passes "button" and matches either.
            if label in name and (not role or role.lower() in role_name.lower()):
                try:
                    node.queryAction()
                    found.append(node)
                    return
                except Exception:
                    pass
            for j in range(node.childCount):
                walk(node.getChildAtIndex(j), depth + 1)
        except Exception:
            return

    walk(app)
    if not found:
        print("false")
        return 1
    try:
        rc = found[0].queryAction().doAction(0)
        print("true" if rc else "false")
        return 0 if rc else 1
    except Exception:
        print("false")
        return 1


if __name__ == "__main__":
    sys.exit(main())
