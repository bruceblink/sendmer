#!/usr/bin/env python3
"""Fail-closed evidence and workload tests; these do not replace a native run."""

import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "run-recovery-benchmark.py"
SPEC = importlib.util.spec_from_file_location("recovery_benchmark_runner", SCRIPT)
runner = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(runner)

WORKLOAD = runner.BASELINE[0]
RECORD = ("recovery_checkpoint files=1 file_bytes=1048576 iterations=2 total_ms=4.000 "
          "avg_ms=2.000 cpu_ms=0.000 peak_rss_bytes=4096 peak_cache_bytes=12 "
          "peak_store_bytes=100 peak_disk_bytes=112")
LOG = "running 1 test\n" + RECORD + "\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured\n"


class BenchmarkRunnerTests(unittest.TestCase):
    def test_exact_metrics_and_zero_cpu_are_valid(self):
        data = runner.parse_metrics(LOG, WORKLOAD)
        self.assertEqual(data["file_bytes"], 1048576)
        self.assertEqual(data["cpu_ms"], 0)
        self.assertEqual(data["peak_disk_bytes"], 112)

    def test_wrong_workload_or_missing_test_cannot_pass(self):
        for log in (
            LOG.replace("file_bytes=1048576", "file_bytes=1"),
            LOG.replace("iterations=2", "iterations=1"),
            LOG.replace("running 1 test", "running 0 tests"),
            LOG.replace("1 passed", "0 passed"),
            LOG.replace("0 failed", "1 failed"),
            LOG.replace(RECORD, ""),
            LOG.replace(RECORD, RECORD + "\n" + RECORD),
        ):
            with self.subTest(log=log), self.assertRaises(ValueError):
                runner.parse_metrics(log, WORKLOAD)

    def test_invalid_or_inconsistent_metrics_are_rejected(self):
        for old, new in (
            ("cpu_ms=0.000", "cpu_ms=nan"),
            ("total_ms=4.000", "total_ms=-1"),
            ("avg_ms=2.000", "avg_ms=3.000"),
            ("peak_rss_bytes=4096", "peak_rss_bytes=0"),
            ("peak_store_bytes=100", "peak_store_bytes=-1"),
            ("peak_disk_bytes=112", "peak_disk_bytes=113"),
            ("peak_disk_bytes=112", "peak_disk_bytes=112 files=1"),
            ("peak_disk_bytes=112", "unexpected=112"),
        ):
            with self.subTest(new=new), self.assertRaises(ValueError):
                runner.parse_metrics(LOG.replace(old, new), WORKLOAD)

    def test_import_distinctness_and_metric_contract(self):
        workload = runner.IMPORT_SMOKE[1]
        record = ("sender_import pattern=unique-v1 files=1000 file_bytes=64 distinct_payloads=1000 "
                  "logical_payload_bytes=64000 import_budget_bytes=None setup_ms=5.000 setup_cpu_ms=0.000 "
                  "setup_peak_rss_bytes=4096 verified_store_bytes=128000 verify_ms=2.000 close_ms=1.000")
        log = "running 1 test\n" + record + "\ntest result: ok. 1 passed; 0 failed; 0 ignored;"
        self.assertEqual(runner.parse_import_metrics(log, workload)["distinct_payloads"], 1000)
        for old, new in (
            ("distinct_payloads=1000", "distinct_payloads=1"),
            ("logical_payload_bytes=64000", "logical_payload_bytes=0"),
            ("pattern=unique-v1", "pattern=repeated-v1"),
            ("import_budget_bytes=None", "import_budget_bytes=Some(1)"),
            ("setup_cpu_ms=0.000", "setup_cpu_ms=nan"),
            ("verified_store_bytes=128000", "verified_store_bytes=0"),
            ("running 1 test", "running 0 tests"),
            ("0 failed", "1 failed"),
            (record, record + "\n" + record),
        ):
            with self.subTest(new=new), self.assertRaises(ValueError):
                runner.parse_import_metrics(log.replace(old, new), workload)

    def test_import_environment_and_failure_are_fail_closed(self):
        workload = runner.IMPORT_SMOKE[0]
        with patch.dict(os.environ, {"SENDMER_BENCH_IMPORT_MEMORY_BYTES": "1",
                                    "SENDMER_BENCH_IMPORT_FILES": "9"}):
            env = runner.import_workload_env(workload)
        self.assertEqual(env["SENDMER_BENCH_IMPORT_FILES"], "1000")
        self.assertNotIn("SENDMER_BENCH_IMPORT_MEMORY_BYTES", env)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for index, code in enumerate([1, None, 0]):
                output = root / str(index)
                output.mkdir()
                def run_logged(_command, _root, log, _timeout, _env):
                    log.write_text("missing actual import result", encoding="utf-8")
                    return code
                with patch.object(runner, "run_logged", side_effect=run_logged):
                    result = runner.run_import_case(root / "test", root, output, workload)
                self.assertEqual(result["status"], "failed")
                self.assertEqual(result["log"]["sha256"], runner.digest_file(output / result["log"]["file"]))

    def test_exact_test_artifact_not_stale_glob(self):
        def artifact(path, name="sendmer", kind=None, test=True):
            return json.dumps({"reason": "compiler-artifact", "target": {
                "name": name, "kind": kind or ["lib"]}, "profile": {"test": test},
                "executable": path})
        other = artifact("unrelated", name="dependency")
        bin_artifact = artifact("bin", kind=["bin"])
        valid = artifact("target/debug/deps/sendmer-test")
        self.assertEqual(runner.build_artifact("\n".join([other, bin_artifact, valid])),
                         Path("target/debug/deps/sendmer-test"))
        for log in (other, valid + "\n" + artifact("another-test")):
            with self.assertRaises(RuntimeError):
                runner.build_artifact(log)

    def test_workloads_override_inherited_benchmark_values(self):
        with patch.dict(os.environ, {"SENDMER_BENCH_RECOVERY_BYTES": "99",
                                    "SENDMER_BENCH_RECOVERY_FILES": "9",
                                    "SENDMER_BENCH_RECOVERY_TIMINGS": "1"}):
            env = runner.workload_env(WORKLOAD)
        self.assertEqual(env["SENDMER_BENCH_RECOVERY_FILES"], "1")
        self.assertEqual(env["SENDMER_BENCH_RECOVERY_BYTES"], "1048576")
        self.assertNotIn("SENDMER_BENCH_RECOVERY_TIMINGS", env)

    def test_exit_and_timeout_never_pass_even_with_good_metrics(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for index, code in enumerate([1, None, 0]):
                output = root / str(index)
                output.mkdir()
                def run_logged(_command, _root, log, _timeout, _env):
                    log.write_text(LOG, encoding="utf-8")
                    return code
                with patch.object(runner, "run_logged", side_effect=run_logged):
                    result = runner.run_case(root / "test", root, output, WORKLOAD)
                self.assertEqual(result["status"], "passed" if code == 0 else "failed")
                log = output / result["log"]["file"]
                self.assertEqual(result["log"]["sha256"], runner.digest_file(log))
                self.assertEqual(result["log"]["timed_out"], code is None)


if __name__ == "__main__":
    unittest.main()
