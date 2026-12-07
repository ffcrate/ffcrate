import time

from .common import AgentError, write_json


def wait_for(session, expect, window="0", remembered=None, timeout=8):
    if type(timeout) not in (int, float) or not 0 < timeout <= 30:
        raise AgentError("The expectation timeout must be greater than zero and at most 30 seconds")
    if "keyboard" in expect and expect["keyboard"] not in ("shown", "hidden"):
        raise AgentError("Keyboard expectation must be shown or hidden")
    deadline = time.monotonic() + timeout
    last = "No frame received"
    stable = 0
    before = None
    required = 3 if "keyboard" in expect else 1
    while True:
        try:
            snapshot = session.snapshot(window)
            if not snapshot["presented"]:
                raise AgentError("Waiting for the window to present")
            element = session.select(expect["selector"], window, snapshot) if "selector" in expect else None
            inset = snapshot["keyboardInset"]
            if "keyboard" in expect and (inset > 1) != (expect["keyboard"] == "shown"):
                raise AgentError(f"Keyboard inset is {inset:.1f}")
            if "route" in expect and snapshot["route"] != expect["route"]:
                raise AgentError(f"The window is showing {snapshot['route']!r}")
            if element:
                for key in ("value", "focused", "enabled", "presented"):
                    actual = element.get(key, True if key == "presented" else None)
                    if key in expect and actual != expect[key]:
                        raise AgentError(f"{element['name']} {key} is {actual!r}")
                if expect.get("aboveKeyboard"):
                    viewport = snapshot["viewport"]
                    _, top, _, height = element["frame"]
                    if not viewport or top + height > min(viewport["visibleHeight"], viewport["height"] - inset) + 1:
                        raise AgentError("The element extends below the keyboard boundary")
                if "heightAbove" in expect:
                    prior = (remembered or {}).get(expect["heightAbove"])
                    if prior is None:
                        raise AgentError("Unknown remembered element")
                    if element["frame"][3] <= prior["frame"][3] + 1:
                        raise AgentError(f"The field is {element['frame'][3]:.1f} units tall")
            sample = (round(inset), tuple(map(round, element["frame"])) if element else None)
            stable = stable + 1 if sample == before else 1
            before = sample
            if stable >= required:
                return element, snapshot
            last = "Waiting for stable presentation"
        except (AgentError, OSError, ValueError) as error:
            last = str(error)
            stable = 0
            before = None
        if time.monotonic() >= deadline:
            raise AgentError(f"Expectation did not pass: {last}")
        time.sleep(0.12)


def perform(session, step, window="0"):
    op = step["op"]
    if op in ("tap", "focus", "activate", "scroll-forward", "scroll-backward"):
        element = session.select(step["selector"], window)
        return session.rpc(op, window, element["id"])
    if op == "open":
        return session.rpc("open", window, step["route"])
    if op == "type":
        return session.rpc("type", window, step["text"])
    if op == "key":
        return session.rpc("key", window, step["key"])
    if op == "keyboard":
        return session.rpc("keyboard", window, step["state"])
    if op == "capture":
        return session.screenshot(step["name"], window)
    if op == "trace":
        trace = session.rpc("trace", window, step["state"])
        if step["state"] == "stop":
            path = session.artifacts / "trace.json"
            return {"artifact": write_json(path, trace)}
        return trace
    if op == "swipe":
        return swipe(session, window, step["selector"], step["direction"])
    raise AgentError(f"Unknown scenario operation {op!r}")


def swipe(session, window, selector, direction):
    x, y, width, height = session.select(selector, window)["frame"]
    if direction not in ("up", "down", "left", "right"):
        raise AgentError("Choose up, down, left or right")
    offset = {"up": (0, -height * 0.3), "down": (0, height * 0.3),
              "left": (-width * 0.3, 0), "right": (width * 0.3, 0)}[direction]
    cx, cy = x + width / 2, y + height / 2
    ox, oy = offset
    session.rpc("pointer", window, "down", cx - ox, cy - oy)
    try:
        for index in range(1, 9):
            ratio = index / 4 - 1
            time.sleep(0.025)
            session.rpc("pointer", window, "move", cx + ox * ratio, cy + oy * ratio)
        return session.rpc("pointer", window, "up", cx + ox, cy + oy)
    except (AgentError, OSError):
        session.rpc("pointer", window, "cancel", cx, cy)
        raise


def replay(session, scenario, window="0"):
    if scenario.get("schema") != 1 or not isinstance(scenario.get("steps"), list):
        raise AgentError("Expected scenario schema 1 with a steps array")
    if len(scenario["steps"]) > 120:
        raise AgentError("A scenario may contain at most 120 steps")
    if not scenario["steps"] or any(not isinstance(step, dict) for step in scenario["steps"]):
        raise AgentError("Provide at least one scenario step object")
    session = session.for_replay()
    started = time.monotonic()
    report = {"scenario": scenario.get("name", "UI scenario"), "target": session.public(), "steps": []}
    remembered = {}
    recording = False
    for step in scenario["steps"]:
        entry = {"operation": step.get("op"), "label": step.get("label")}
        report["steps"].append(entry)
        try:
            if step["op"] == "expect":
                element, snapshot = wait_for(session, step, window, remembered, step.get("timeout", 8))
                if "remember" in step:
                    remembered[step["remember"]] = element
                entry.update(element=element, keyboardInset=snapshot["keyboardInset"], viewport=snapshot["viewport"])
            else:
                entry["result"] = perform(session, step, window)
                if step["op"] == "trace":
                    recording = step["state"] == "start"
            entry["passed"] = True
        except (AgentError, OSError, ValueError, KeyError) as error:
            entry.update(passed=False, error=str(error))
            try:
                snapshot = session.snapshot(window)
                write_json(session.artifacts / "failure-tree.json", snapshot)
                entry["failureImage"] = session.screenshot("failure", window)
            except (AgentError, OSError, ValueError):
                pass
            break
    if recording:
        try:
            report["partialTrace"] = perform(session, {"op": "trace", "state": "stop"}, window)
        except (AgentError, OSError, ValueError):
            pass
    report["passed"] = all(step["passed"] for step in report["steps"])
    report["durationMs"] = round((time.monotonic() - started) * 1000)
    report["artifact"] = str(session.artifacts / "report.json")
    write_json(session.artifacts / "report.json", report)
    return report
