"""Check the fixture entry point without opening sockets or requiring privileges."""
import subprocess
import sys
import unittest
from pathlib import Path


class FixtureAssertions(unittest.TestCase):
    def test_optimized_interpreter_refuses_to_start(self):
        fixture = Path(__file__).with_name("quic_network.py")
        for flag in ("-O", "-OO"):
            with self.subTest(flag=flag):
                result = subprocess.run(
                    [sys.executable, "-B", flag, str(fixture), "--help"],
                    capture_output=True, timeout=10, check=False,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stderr.strip(), b"QUIC fixture requires Python assertions")


if __name__ == "__main__":
    unittest.main()
