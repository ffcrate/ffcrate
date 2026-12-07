"""Summarize local verification and symbolicate reports from archived builds."""
import json
import math
import re
from statistics import median

from . import project
from .common import AgentError, MAX_JSON, ROOT, STATE, local_file, name, read_json, run, write_json


def trace_summary(relative):
    trace = read_json(local_file(ROOT, relative))
    if not isinstance(trace.get("traceEvents"), list) or not isinstance(trace.get("ffcrate"), dict):
        raise AgentError("Expected an FFCrate Chrome Trace export")
    phases = {}
    counters = {}
    for event in trace["traceEvents"]:
        phase = event.get("ph")
        metric = event.get("name")
        duration = event.get("dur")
        if phase == "X" and type(duration) in (int, float) and math.isfinite(duration) and duration >= 0:
            phases.setdefault(metric, []).append(duration)
        if phase == "C":
            for key, value in event.get("args", {}).items():
                interval = counters.setdefault((metric, key), [value, value, value])
                interval[:] = [min(interval[0], value), max(interval[1], value), value]
    timing = {}
    for phase, samples in sorted(phases.items()):
        samples.sort()
        timing[phase] = {"samples": len(samples), "medianMs": median(samples) / 1000,
                         "p95Ms": samples[math.ceil(0.95 * len(samples)) - 1] / 1000, "maxMs": samples[-1] / 1000}
    return {"recording": trace["ffcrate"], "timings": timing,
            "counters": [{"name": metric, "unit": unit, "min": interval[0], "max": interval[1], "last": interval[2]}
                         for (metric, unit), interval in sorted(counters.items())]}


def evaluation(paths):
    if not 1 <= len(paths) <= 24 or any(not isinstance(path, str) for path in paths):
        raise AgentError("Supply between 1 and 24 replay report paths")
    groups = {}
    for relative in paths:
        path = local_file(ROOT, relative)
        report = read_json(path)
        steps = report.get("steps")
        duration = report.get("durationMs")
        if not isinstance(steps, list) or type(report.get("passed")) is not bool or type(duration) is not int or duration < 0:
            raise AgentError(f"Expected a UI replay report: {path.name}")
        target = report.get("target", {})
        key = (report.get("scenario", "UI scenario"), target.get("platform", "unknown"))
        groups.setdefault(key, []).append((path, report))
    results = []
    for (scenario, platform), reports in sorted(groups.items()):
        failed = [{"report": str(path), "operation": step["operation"], "error": step.get("error")}
                  for path, report in reports for step in report["steps"] if not step.get("passed")]
        durations = [report["durationMs"] for _, report in reports if report["passed"]]
        results.append({"scenario": scenario, "platform": platform, "runs": len(reports),
                        "passed": len(durations), "medianPassedDurationMs": median(durations) if durations else None,
                        "failures": failed, "reports": [str(path) for path, _ in reports]})
    return {"passed": all(result["passed"] == result["runs"] for result in results), "groups": results}


def compare_replays(current, baseline):
    result = evaluation(current)
    reference = evaluation(baseline)
    groups = {(item["scenario"], item["platform"]): item for item in reference["groups"]}
    for group in result["groups"]:
        prior = groups.get((group["scenario"], group["platform"]))
        if prior is None:
            continue
        before = prior["medianPassedDurationMs"]
        after = group["medianPassedDurationMs"]
        group["baseline"] = {"runs": prior["runs"], "passed": prior["passed"], "reports": prior["reports"],
                             "medianPassedDurationMs": before, "medianDeltaMs": after - before if after is not None and before is not None else None,
                             "passRateDeltaPoints": round(100 * (group["passed"] / group["runs"] - prior["passed"] / prior["runs"]), 2)}
    return result


def verification(replays, artifacts, output, package=None):
    if len(artifacts) > 24 or any(not isinstance(path, str) for path in artifacts):
        raise AgentError("Supply at most 24 build artifact paths")
    result = {"schema": 1, "sdkVersion": project.sdk_version(), "dependencies": project.dependency_check(),
              "artifacts": [project.artifact_report(local_file(ROOT, path)) for path in artifacts]}
    if replays:
        result["ui"] = evaluation(replays)
    if package:
        result["compiler"] = project.check(package, test=True)
    result["passed"] = all(result[key]["passed"] for key in ("dependencies", "ui", "compiler") if key in result)
    path = STATE / "verification" / (name(output).removesuffix(".json") + ".json")
    result["report"] = write_json(path, result)
    return result


def address(value):
    if type(value) is int and 0 <= value < 2**64:
        return value
    if isinstance(value, str) and re.fullmatch(r"(?:0x)?[0-9a-fA-F]{1,16}", value):
        return int(value, 16)
    return None


def build_id(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-zA-Z0-9_.-]{1,100}", value):
        return None
    return value.casefold()


def frame(image, identifier=None, pc=None, base=None, function=None, location=None):
    return {"image": image, "buildId": build_id(identifier), "address": address(pc),
            "imageBase": address(base), "function": function, "location": location}


def apple(payload):
    images = payload.get("usedImages", [])
    frames = []
    for thread in payload.get("threads", []):
        for item in thread.get("frames", []):
            index = item.get("imageIndex")
            offset = address(item.get("imageOffset"))
            if type(index) is not int or not 0 <= index < len(images) or offset is None:
                continue
            image = images[index]
            base = address(image.get("base"))
            if base is not None:
                frames.append(frame(image.get("name"), image.get("uuid"), base + offset, base, item.get("symbol")))
    return "Apple crash report", frames


def sentry(payload):
    images = payload.get("debug_meta", {}).get("images", [])
    frames = []
    for exception in payload.get("exception", {}).get("values", []):
        for item in exception.get("stacktrace", {}).get("frames", []):
            pc = address(item.get("instruction_addr"))
            image = next((img for img in images if image_contains(img, pc)), {})
            frames.append(frame(item.get("package") or image.get("code_file"),
                                image.get("debug_id") or image.get("code_id"), pc, image.get("image_addr"),
                                item.get("function"), item.get("filename")))
    return "Sentry event", frames


def image_contains(image, pc):
    base = address(image.get("image_addr"))
    size = image.get("image_size")
    return pc is not None and base is not None and type(size) is int and base <= pc < base + size


def android(text):
    # Android tombstones and Play Vitals use a relative PC for native frames.
    pattern = r"^[ \t]*#\d+\s+pc\s+([a-fA-F0-9]+)\s+(\S+)([^\n]*)"
    frames = []
    for pc, image, suffix in re.findall(pattern, text, re.MULTILINE):
        marker = re.search(r"\(BuildId:\s*([a-fA-F0-9]+)\)\s*$", suffix)
        function = (suffix[:marker.start()] if marker else suffix).strip().removeprefix("(").removesuffix(")")
        frames.append(frame(image, marker[1] if marker else None, pc, 0, function or None))
    return "Android native report", frames


def parse_report(text):
    try:
        payload = json.loads(text)
    except ValueError:
        # A modern .ips has a JSON metadata line before the crash body.
        first, _, remainder = text.partition("\n")
        if first.lstrip().startswith("{") and remainder.lstrip().startswith("{"):
            payload = json.loads(remainder)
        else:
            return android(text)
    if not isinstance(payload, dict):
        raise AgentError("Expected a crash report object")
    if "usedImages" in payload and "threads" in payload:
        return apple(payload)
    if "exception" in payload:
        return sentry(payload)
    if isinstance(payload.get("reportText"), str):
        return android(payload["reportText"])
    if payload.get("schema") == 1 and isinstance(payload.get("frames"), list):
        return "FFCrate crash export", [frame(row.get("image"), row.get("buildId"), row.get("address"),
                                              row.get("imageBase"), row.get("function"), row.get("location"))
                                         for row in payload["frames"]]
    raise AgentError("Unrecognized crash export format")


def symbolicate(row, archive, verified):
    identifier = row["buildId"]
    pc, base = row["address"], row["imageBase"]
    if not identifier or identifier not in archive or pc is None or base is None or pc < base:
        return row
    entry = archive[identifier]
    bundle = local_file(ROOT, entry["path"])
    if identifier not in verified:
        if project.artifact_report(bundle)["sha256"] != entry["sha256"].casefold():
            raise AgentError(f"The archived symbol hash does not match build {identifier}")
        verified.add(identifier)
    if entry["format"] == "macho":
        architecture = entry.get("arch", "arm64")
        if architecture not in ("arm64", "arm64e", "x86_64"):
            raise AgentError("Unsupported Mach-O symbol architecture")
        command = ["xcrun", "atos", "-o", bundle, "-arch", architecture, "-l", hex(base), hex(pc)]
    elif entry["format"] in ("elf", "pe"):
        command = ["llvm-symbolizer", "--functions", "--inlines", "--relative-address", "--obj", bundle, hex(pc - base)]
    else:
        raise AgentError("Unknown local symbols format")
    resolved = run(command, timeout=15).stdout.decode("utf-8", "replace").strip()
    if resolved and not resolved.startswith("??") and resolved.lower() != hex(pc):
        row["symbolicated"] = resolved
    return row


def crash_report(relative, symbols=None):
    path = local_file(ROOT, relative)
    with path.open("rb") as source:
        data = source.read(MAX_JSON + 1)
    if len(data) > MAX_JSON:
        raise AgentError("The crash report exceeds 16 MiB")
    kind, frames = parse_report(data.decode("utf-8-sig"))
    if not frames:
        raise AgentError("No native or structured stack frames were found")
    if symbols:
        catalog = read_json(local_file(ROOT, symbols))
        if catalog.get("schema") != 1 or not isinstance(catalog.get("builds"), dict):
            raise AgentError("Expected a schema 1 symbol archive")
        archive = {identifier.casefold(): entry for identifier, entry in catalog["builds"].items()}
        verified = set()
        for row in frames[:256]:
            symbolicate(row, archive, verified)
    return {"format": kind, "totalFrames": len(frames), "frames": frames[:256]}
