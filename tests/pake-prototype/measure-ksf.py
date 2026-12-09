#!/usr/bin/env python3
"""Opt-in Linux process-level resource measurements, not a production RSS gate."""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
TEST = "control::approval::resource_probe::ksf_resource_sample"
# libtest may prefix the first captured line with the exact test name.
RECORD = re.compile(
    rf"^(?:test {re.escape(TEST)} \.\.\. )?ksf_sample "
    r"workers=(\d+) reserved_kib=(\d+) wall_us=(\d+) worker_us=([0-9,]+|-)$",
    re.M,
)


def build():
    # Identify the actual executable from Cargo's artifact message, never
    # guess a target directory or reuse a stale test binary.
    result = subprocess.run(
        ["cargo", "test", "--locked", "--manifest-path", str(HERE / "Cargo.toml"),
         "--test", "exchange", "--no-run", "--message-format=json"],
        check=True, text=True, stdout=subprocess.PIPE, timeout=900,
    )
    candidates = [
        item["executable"] for line in result.stdout.splitlines()
        if (item := json.loads(line)).get("reason") == "compiler-artifact"
        and item["target"]["name"] == "exchange" and item.get("executable")
    ]
    if len(candidates) != 1 or not Path(candidates[0]).is_file():
        raise RuntimeError("expected exactly one exchange test executable")
    return candidates[0]


def sample(binary, workers):
    # wait4 returns the peak RSS and CPU usage of this exact child, not the
    # cumulative maximum of all subprocesses. Linux ru_maxrss is in KiB.
    env = os.environ.copy()
    env["SENDMER_PAKE_RESOURCE_WORKERS"] = str(workers)
    with tempfile.TemporaryFile() as output:
        with subprocess.Popen(
            [binary, "--exact", TEST, "--ignored", "--nocapture", "--test-threads=1"],
            stdout=output, stderr=subprocess.STDOUT, env=env,
        ) as child:
            start = time.monotonic()
            while True:
                pid, status, usage = os.wait4(child.pid, os.WNOHANG)
                if pid:
                    child.returncode = os.waitstatus_to_exitcode(status)
                    break
                if time.monotonic() - start >= 30:
                    child.kill()
                    _, status, _ = os.wait4(child.pid, 0)
                    child.returncode = os.waitstatus_to_exitcode(status)
                    raise RuntimeError("KSF sample process exceeded 30 s")
                time.sleep(0.01)
            elapsed_ms = (time.monotonic() - start) * 1000
        output.seek(0)
        log = output.read().decode("utf-8", errors="strict")
        matches = RECORD.findall(log)
        if child.returncode != 0 or len(matches) != 1:
            raise RuntimeError(f"sample failed: status={child.returncode}, output={log}")
        actual, reserved, wall_us, values = matches[0]
        times = [] if values == "-" else [int(x) for x in values.split(",")]
        if int(actual) != workers or len(times) != workers or int(reserved) != workers * 65536:
            raise RuntimeError("invalid resource evidence")
        return {
            "workers": workers,
            "reserved_kib": int(reserved),
            "ksf_batch_wall_ms": int(wall_us) / 1000,
            "ksf_worker_ms": [x / 1000 for x in times],
            "process_wall_ms": round(elapsed_ms, 3),
            "process_cpu_ms": round((usage.ru_utime + usage.ru_stime) * 1000, 3),
            "peak_rss_kib": usage.ru_maxrss,
        }


def read_optional(path):
    try:
        return Path(path).read_text().strip()
    except OSError:
        return None


def summarize(samples):
    fields = ("ksf_batch_wall_ms", "process_wall_ms", "process_cpu_ms", "peak_rss_kib")
    return {name: {
        "min": min(row[name] for row in samples),
        "median": statistics.median(row[name] for row in samples),
        "max": max(row[name] for row in samples),
    } for name in fields}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--samples", type=int, default=5)
    parser.add_argument("--output", type=Path, required=True, help="new JSON evidence file")
    args = parser.parse_args()
    if sys.platform != "linux" or not hasattr(os, "wait4"):
        parser.error("requires Linux wait4 per-child resource accounting")
    if not 1 <= args.samples <= 20:
        parser.error("samples must be between 1 and 20 per concurrency level")
    if args.output.exists():
        parser.error("output already exists; choose a new evidence path")
    binary = build()
    rows = []
    # Interleave levels to reduce sensitivity to a fixed warmup order.
    for index in range(args.samples):
        for workers in ((0, 1, 2) if index % 2 == 0 else (2, 1, 0)):
            row = sample(binary, workers)
            row["round"] = index + 1
            rows.append(row)
    cpuinfo = read_optional("/proc/cpuinfo") or ""
    model = re.search(r"^model name\s*:\s*(.+)$", cpuinfo, re.M)
    report = {
        "schema_version": 1,
        "scope": "isolated synthetic test-profile KSF, no network or production adapter",
        "profile": "Cargo test, argon2/blake2 opt-level=2",
        "platform": platform.system() + " " + platform.machine(),
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "cpu_model": model.group(1) if model else None,
        "affinity_cpus": len(os.sched_getaffinity(0)),
        "cgroup_cpu_max": read_optional("/sys/fs/cgroup/cpu.max"),
        "cgroup_memory_max": read_optional("/sys/fs/cgroup/memory.max"),
        "samples_per_level": args.samples,
        "samples": rows,
        "summary": {str(n): summarize([x for x in rows if x["workers"] == n])
                    for n in range(3)},
    }
    # Exclusive create prevents overwriting earlier evidence.
    with args.output.open("x", encoding="utf-8") as output:
        json.dump(report, output, indent=2, allow_nan=False)
        output.write("\n")
    print(json.dumps(report["summary"], indent=2))


if __name__ == "__main__":
    main()
