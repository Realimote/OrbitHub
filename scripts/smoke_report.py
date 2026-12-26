"""Summarize a local Phase 4 log without copying log messages or user data."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re


def percentiles(samples):
    values = sorted(samples)
    return {
        "count": len(values),
        **{f"p{p}_us": values[(p * len(values) + 99) // 100 - 1] for p in (50, 95)},
    }


def reports(lines):
    # A smoke ZIP can be reused across several launches. Never pool builds.
    build = None
    timings = defaultdict(list)
    returns = Counter()
    routing = Counter()
    idle = []
    focus = {}

    def has_samples():
        return bool(focus or timings or returns or idle or routing)

    def snapshot(summary_seen=False):
        frames = len(timings.get("hook", ()))
        return {
            "build": build,
            "summary_seen": summary_seen,
            "focus": dict(focus),
            "hook_frame_delta": focus["focused"] - frames if focus else None,
            "routing": dict(routing),
            "returns": dict(returns),
            "idle_median_bytes": list(idle),
            "latency": {key: percentiles(values) for key, values in timings.items()},
        }

    for line in lines:
        line = re.sub(r"\x1b\[[0-9;]*m", "", line).strip()
        marker = re.fullmatch(r"build=([0-9a-fA-F]{64})", line)
        if "gpui-window:" in line:
            # The quit summary may be the only record of a missed activation.
            counts = re.search(r"hook_focus=(\d+)/(\d+) consecutive=(\d+) best=(\d+)", line)
            if counts:
                focus = dict(zip(("focused", "attempts", "consecutive", "best"), map(int, counts.groups())))
                missing = re.search(r"\bmissing_frames=(\d+)", line)
                if missing:
                    focus["missing_frames_all_sources"] = int(missing[1])
        # Rolling logs can restart after a crash without a build or quit line.
        # A smoke script's build marker precedes the first startup message.
        summary = "gpui-window: summary " in line
        restart = "gpui-window: startup takeover=" in line and has_samples()
        if marker or summary or restart:
            if has_samples():
                yield snapshot(summary_seen=summary)
            timings.clear()
            returns.clear()
            routing.clear()
            idle.clear()
            focus.clear()
            build = marker[1].lower() if marker else None
            continue
        if "gpui-window:" in line:
            passed = re.search(r"\bnative_win_presses=(\d+)", line)
            if passed:
                routing["native_win_presses"] += int(passed[1])
            suppressed = re.search(r"\bsuppressed=(policy_changed|policy|fullscreen)\b", line)
            if suppressed:
                routing[suppressed[1]] += 1
            frame = re.search(r"source=(WinTap|WinSearch) first_frame_us=(\d+)", line)
            if frame:
                timings["hook"].append(int(frame[2]))
                timings[frame[1]].append(int(frame[2]))
            memory = re.search(r"idle_rss_median_bytes=(\d+)", line)
            if memory:
                idle.append(int(memory[1]))
            status = re.search(r"return=(immediate|delayed|unconfirmed|superseded|skipped)\b", line)
            if status:
                key = status[1]
                if key == "skipped" and "requested=true" in line:
                    key = "requested_skipped"
                returns[key] += 1
        elif "search batch" in line:
            batch = re.search(r'batch="?(local|files)"? .*?search_us=(\d+)', line)
            if batch:
                timings[batch[1]].append(int(batch[2]))
        elif "first visible file" in line:
            paint = re.search(r"provider=(Everything|Listary) glass=(true|false) file_paint_us=(\d+)", line)
            if paint:
                timings[f"{paint[1]}_paint_glass_{paint[2]}"].append(int(paint[3]))
    if has_samples():
        yield snapshot()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    with args.log.open(encoding="utf-8-sig", errors="replace") as source:
        print(json.dumps(list(reports(source)), indent=2))
