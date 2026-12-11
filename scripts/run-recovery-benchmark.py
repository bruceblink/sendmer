#!/usr/bin/env python3
"""Run the real ignored P13.1 checkpoint benchmark in fresh native test processes.

The checkpoint baseline retains the published identical-content workloads.
Optional paired sender imports use real independent filesystem files and a
separate evidence contract. Neither measures network throughput or power-loss
durability.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

TEST_NAME = "core::receive_cache::snapshot::tests::recovery_checkpoint_resource_baseline"
CONTRACT = "complete-collection-layout-v2"
IMPORT_TEST_NAME = "core::sender::tests::import_scale::sender_import_resource_baseline"
IMPORT_CONTRACT = "filesystem-collection-content-v1"
IMPORT_SMOKE = tuple(
    {"id": f"import-{pattern}", "pattern": pattern, "files": 1000, "file_bytes": 64}
    for pattern in ("repeated-v1", "unique-v1")
)
IMPORT_SCOPE = {
    "setup": "actual sender setup, including filesystem import and router initialization; fixture generation excluded",
    "cpu": "process CPU delta during sender setup",
    "rss": "process lifetime peak at setup return, including fixture preparation; separate process per case",
    "disk": "logical store file lengths after sync and content verification; not allocated blocks or peak disk",
    "verification": "read real collection and every distinct blob, compare names, lengths, hashes and completeness",
    "cleanup": "checked sender close and absence of owned store; not power-loss durability",
}

MIB = 1024 * 1024
BASELINE = (
    {"id": "single-1mib", "files": 1, "file_bytes": MIB, "iterations": 2},
    {"id": "single-1gib", "files": 1, "file_bytes": 1024 * MIB, "iterations": 1},
    {"id": "collection-100000", "files": 100_000, "file_bytes": 1, "iterations": 1},
)
SMOKE = (
    {"id": "collection-4", "files": 4, "file_bytes": 4096, "iterations": 2},
    BASELINE[0],
)
INTEGER_FIELDS = (
    "files", "file_bytes", "iterations", "peak_rss_bytes",
    "peak_cache_bytes", "peak_store_bytes", "peak_disk_bytes",
)
TIME_FIELDS = ("total_ms", "avg_ms", "cpu_ms")
SCOPE = {
    "elapsed": "checkpoint calls plus directory length sampling; import and initial sync excluded",
    "cpu": "process CPU delta over the same measurement loop",
    "rss": "whole test process lifetime peak RSS or Windows peak working set",
    "disk": "sampled logical file lengths; sum of separate cache and store peaks, not allocated blocks",
    "collection": "logical file entries reuse identical payload bytes; blob deduplication is intentional",
    "durability": "complete checkpoint assertion, not a power-loss experiment",
}


def read_text(path):
    return path.read_text(encoding="utf-8", errors="replace")


def digest_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(MIB), b""):
            digest.update(block)
    return digest.hexdigest()


def evidence(path, returncode):
    return {"file": path.name, "sha256": digest_file(path), "bytes": path.stat().st_size,
            "returncode": returncode, "timed_out": returncode is None}


def run_logged(command, root, path, timeout, env):
    with path.open("xb") as log:
        try:
            result = subprocess.run(command, cwd=root, env=env, stdout=log,
                                    stderr=subprocess.STDOUT, timeout=timeout, check=False)
            return result.returncode
        except subprocess.TimeoutExpired:
            log.write(b"\n[benchmark runner: command timed out]\n")
            return None


def capture(command, root):
    return subprocess.check_output(command, cwd=root, timeout=15).decode("utf-8").strip()


def provenance(root, expected_host):
    rustc = capture(["rustc", "-vV"], root)
    hosts = [line.removeprefix("host: ") for line in rustc.splitlines() if line.startswith("host: ")]
    if len(hosts) != 1 or (expected_host and hosts[0] != expected_host):
        raise RuntimeError("Rust host does not match the requested native runner")
    host = hosts[0]
    system = platform.system()
    native_os = {"Windows": "-windows-", "Linux": "-linux-", "Darwin": "-apple-darwin"}
    if system not in native_os or native_os[system] not in host:
        raise RuntimeError("Benchmark requires a supported native host")
    architecture = {"amd64": "x86_64", "x86_64": "x86_64", "arm64": "aarch64", "aarch64": "aarch64"}
    if host.split("-", 1)[0] != architecture.get(platform.machine().lower()):
        raise RuntimeError("Rust host architecture differs from the running machine")
    return {
        "commit": capture(["git", "rev-parse", "HEAD"], root),
        "tree": capture(["git", "rev-parse", "HEAD^{tree}"], root),
        "working_tree_clean": not capture(["git", "status", "--porcelain"], root),
        "rustc": rustc, "cargo": capture(["cargo", "--version"], root),
        "rust_host": host, "os": system, "os_release": platform.release(),
        "machine": platform.machine(),
        "github_run_id": os.environ.get("GITHUB_RUN_ID"),
        "github_run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
        "github_event": os.environ.get("GITHUB_EVENT_NAME"),
    }


def build_artifact(log):
    # Cargo's structured output identifies the real unit-test executable.
    # Do not guess a stale binary from target/debug/deps.
    candidates = set()
    for line in log.splitlines():
        if not line.startswith("{"):
            continue
        try:
            record = json.loads(line)
        except json.JSONDecodeError:
            continue
        if (record.get("reason") == "compiler-artifact"
                and record.get("target", {}).get("name") == "sendmer"
                and record.get("target", {}).get("kind") == ["lib"]
                and record.get("profile", {}).get("test") is True
                and record.get("executable")):
            candidates.add(record["executable"])
    if len(candidates) != 1:
        raise RuntimeError("Cargo did not identify one unique sendmer library test executable")
    return Path(next(iter(candidates)))


def parse_metrics(log, workload):
    if len(re.findall(r"(?m)^running 1 test\s*$", log)) != 1 or len(re.findall(
        r"(?m)^test result: ok\. 1 passed; 0 failed; 0 ignored;", log
    )) != 1:
        raise ValueError("The exact ignored benchmark did not report one passing test")
    lines = re.findall(r"(?m)\brecovery_checkpoint (files=[^\r\n]+)$", log)
    if len(lines) != 1:
        raise ValueError("Expected exactly one benchmark metrics record")
    values = {}
    for field in lines[0].split():
        key, sep, value = field.partition("=")
        if not sep or key in values:
            raise ValueError("Malformed or duplicated metrics field")
        values[key] = value
    if set(values) != set(INTEGER_FIELDS + TIME_FIELDS):
        raise ValueError("Unexpected benchmark metrics schema")
    metrics = {}
    for key in INTEGER_FIELDS:
        if not re.fullmatch(r"[0-9]+", values[key]):
            raise ValueError(f"Invalid integer metric: {key}")
        metrics[key] = int(values[key])
    for key in TIME_FIELDS:
        value = float(values[key])
        if not math.isfinite(value) or value < 0:
            raise ValueError(f"Invalid timing metric: {key}")
        metrics[key] = value
    for key in ("files", "file_bytes", "iterations"):
        if metrics[key] != workload[key]:
            raise ValueError(f"Measured workload differs from request: {key}")
    if min(metrics["peak_rss_bytes"], metrics["peak_cache_bytes"], metrics["peak_store_bytes"]) <= 0:
        raise ValueError("A required resource sample is absent")
    if metrics["peak_disk_bytes"] != metrics["peak_cache_bytes"] + metrics["peak_store_bytes"]:
        raise ValueError("Inconsistent logical disk totals")
    if abs(metrics["avg_ms"] - metrics["total_ms"] / metrics["iterations"]) > 0.002:
        raise ValueError("Inconsistent elapsed and average timings")
    return metrics


def workload_env(workload):
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("SENDMER_BENCH_RECOVERY_")}
    env.update({
        "SENDMER_BENCH_RECOVERY_FILES": str(workload["files"]),
        "SENDMER_BENCH_RECOVERY_FILE_BYTES": str(workload["file_bytes"]),
        "SENDMER_BENCH_RECOVERY_ITERATIONS": str(workload["iterations"]),
        "SENDMER_BENCH_RECOVERY_BYTES": str(workload["files"] * workload["file_bytes"]),
        "CARGO_TERM_COLOR": "never",
    })
    return env


def run_case(executable, root, output, workload):
    command = [str(executable), TEST_NAME, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
    log = output / (workload["id"] + ".log")
    code = run_logged(command, root, log, 300, workload_env(workload))
    result = {"workload": workload, "status": "failed", "log": evidence(log, code)}
    if code != 0:
        result["error"] = "benchmark timed out" if code is None else f"test process exited {code}"
        return result
    try:
        result["metrics"] = parse_metrics(read_text(log), workload)
    except (ValueError, OverflowError) as error:
        result["error"] = str(error)
        return result
    result["status"] = "passed"
    return result


def parse_import_metrics(log, workload):
    if len(re.findall(r"(?m)^running 1 test\s*$", log)) != 1 or len(re.findall(
        r"(?m)^test result: ok\. 1 passed; 0 failed; 0 ignored;", log
    )) != 1:
        raise ValueError("Expected one passing exact import benchmark")
    records = re.findall(r"(?m)\bsender_import (pattern=[^\r\n]+)$", log)
    if len(records) != 1:
        raise ValueError("Expected exactly one import metrics record")
    fields = {}
    for field in records[0].split():
        key, sep, value = field.partition("=")
        if not sep or key in fields:
            raise ValueError("Malformed or duplicate import metric")
        fields[key] = value
    integers = ("files", "file_bytes", "distinct_payloads", "logical_payload_bytes",
                "setup_peak_rss_bytes", "verified_store_bytes")
    timings = ("setup_ms", "setup_cpu_ms", "verify_ms", "close_ms")
    if set(fields) != set(integers + timings + ("pattern", "import_budget_bytes")):
        raise ValueError("Unexpected import metrics schema")
    if fields["pattern"] != workload["pattern"] or fields["import_budget_bytes"] != "None":
        raise ValueError("Import pattern or budget differs from request")
    result = {"pattern": fields["pattern"], "import_budget_bytes": None}
    for key in integers:
        if not re.fullmatch(r"[0-9]+", fields[key]):
            raise ValueError(f"Invalid import integer: {key}")
        result[key] = int(fields[key])
    for key in timings:
        value = float(fields[key])
        if not math.isfinite(value) or value < 0:
            raise ValueError(f"Invalid import timing: {key}")
        result[key] = value
    expected = {"files": workload["files"], "file_bytes": workload["file_bytes"],
                "distinct_payloads": workload["files"] if workload["pattern"] == "unique-v1" else 1,
                "logical_payload_bytes": workload["files"] * workload["file_bytes"]}
    if any(result[key] != value for key, value in expected.items()):
        raise ValueError("Actual import workload differs from request")
    if min(result["setup_peak_rss_bytes"], result["verified_store_bytes"]) <= 0:
        raise ValueError("Required import resource sample missing")
    return result


def import_workload_env(workload):
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("SENDMER_BENCH_IMPORT_")}
    env.update({
        "SENDMER_BENCH_IMPORT_FILES": str(workload["files"]),
        "SENDMER_BENCH_IMPORT_FILE_BYTES": str(workload["file_bytes"]),
        "SENDMER_BENCH_IMPORT_PATTERN": workload["pattern"],
        "CARGO_TERM_COLOR": "never",
    })
    return env


def run_import_case(executable, root, output, workload):
    command = [str(executable), IMPORT_TEST_NAME, "--exact", "--ignored",
               "--nocapture", "--test-threads=1"]
    log = output / (workload["id"] + ".log")
    code = run_logged(command, root, log, 300, import_workload_env(workload))
    result = {"workload": workload, "status": "failed", "log": evidence(log, code)}
    if code != 0:
        result["error"] = "benchmark timed out" if code is None else f"test process exited {code}"
        return result
    try:
        result["metrics"] = parse_import_metrics(read_text(log), workload)
    except (ValueError, OverflowError) as error:
        result["error"] = str(error)
        return result
    result["status"] = "passed"
    return result


def save_report(output, report):
    temporary = output / "report.json.tmp"
    temporary.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    temporary.replace(output / "report.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Fresh evidence directory, outside the repository")
    parser.add_argument("--profile", choices=("smoke", "baseline"), default="baseline")
    parser.add_argument("--include-import-smoke", action="store_true",
                        help="Also measure paired real 1000-file imports in independent test processes")
    parser.add_argument("--expected-host", help="Required exact rustc host, e.g. x86_64-pc-windows-msvc")
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    output = args.output.resolve()
    if output.is_relative_to(root):
        parser.error("Evidence directory must be outside the source tree")
    output.mkdir(parents=True, exist_ok=False)
    workloads = BASELINE if args.profile == "baseline" else SMOKE
    report = {"schema_version": 1, "benchmark_contract": CONTRACT, "profile": args.profile,
              "scope": SCOPE, "status": "failed", "workloads": workloads, "cases": []}
    if args.include_import_smoke:
        report["sender_import"] = {"benchmark_contract": IMPORT_CONTRACT, "scope": IMPORT_SCOPE,
                                   "workloads": IMPORT_SMOKE, "cases": []}
    save_report(output, report)
    try:
        report["provenance"] = provenance(root, args.expected_host)
        if os.environ.get("GITHUB_ACTIONS") == "true" and not report["provenance"]["working_tree_clean"]:
            raise RuntimeError("CI benchmark requires a clean source checkout")
        build_log = output / "build.log"
        command = ["cargo", "test", "--locked", "--all-features", "--lib",
                   "--no-run", "--message-format=json"]
        if args.expected_host:
            # CI explicitly selects its native target; never rely on a runner's
            # inherited cross-compilation settings.
            command.extend(["--target", args.expected_host])
        report["build_command"] = command
        code = run_logged(command, root, build_log, 1200, workload_env(workloads[0]))
        report["build"] = evidence(build_log, code)
        if code != 0:
            raise RuntimeError("Native test executable build did not succeed")
        executable = build_artifact(read_text(build_log))
        executable = (root / executable).resolve()
        if not executable.is_file():
            raise RuntimeError("Cargo's test executable is unavailable")
        report["executable_sha256"] = digest_file(executable)
        save_report(output, report)
        for workload in workloads:
            result = run_case(executable, root, output, workload)
            report["cases"].append(result)
            save_report(output, report)
            print(json.dumps(result, allow_nan=False), flush=True)
        if args.include_import_smoke:
            for workload in IMPORT_SMOKE:
                result = run_import_case(executable, root, output, workload)
                report["sender_import"]["cases"].append(result)
                save_report(output, report)
                print(json.dumps(result, allow_nan=False), flush=True)
        initial = report["provenance"]
        if (capture(["git", "rev-parse", "HEAD"], root) != initial["commit"]
                or capture(["git", "rev-parse", "HEAD^{tree}"], root) != initial["tree"]
                or (initial["working_tree_clean"] and capture(["git", "status", "--porcelain"], root))):
            raise RuntimeError("Source identity or clean working tree changed during measurement")
        checkpoints_ok = len(report["cases"]) == len(workloads) and all(
            case["status"] == "passed" for case in report["cases"])
        imports = report.get("sender_import", {}).get("cases", [])
        imports_ok = not args.include_import_smoke or (
            len(imports) == len(IMPORT_SMOKE) and all(case["status"] == "passed" for case in imports))
        if checkpoints_ok and imports_ok:
            report["status"] = "passed"
    except (RuntimeError, OSError, ValueError, subprocess.SubprocessError) as error:
        report["error"] = str(error)
        print(str(error), file=sys.stderr)
    finally:
        save_report(output, report)
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    sys.exit(main())
