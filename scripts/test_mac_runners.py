"""Tests for mac_runners.py: python3 -m unittest discover -s scripts -p 'test_*.py'

Tests written by Claude.
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mac_runners as mr  # noqa: E402

NO_MAC = "The job was not acquired by Runner of type hosted even after multiple attempts"


def job(name, conclusion, steps=0, job_id=1):
    return {"id": job_id, "name": name, "conclusion": conclusion, "steps": [{}] * steps}


LINUX = job("test (ubuntu-latest)", "success", 9)
MAC = job("test (macos-latest)", "cancelled", job_id=7)


class Retry(unittest.TestCase):
    def ask(self, jobs, attempt=1, newest="abc", messages=(NO_MAC,), **run):
        run = {"status": "completed", "run_attempt": attempt, "head_sha": "abc", **run}
        return mr.retry_reason(run, attempt, newest, jobs, lambda _id: messages)

    def test_a_job_that_got_no_mac_runs_again(self):
        again, why = self.ask([LINUX, MAC, job("release", "skipped")])
        self.assertTrue(again)
        self.assertIn("test (macos-latest)", why)

    def test_a_real_failure_is_left_alone(self):
        self.assertFalse(self.ask([job("test (macos-latest)", "failure", 9)])[0])
        # Also beside a Mac job that got no Mac.
        self.assertFalse(self.ask([MAC, job("lint", "failure", 5)])[0])

    def test_a_job_cancelled_while_waiting_is_left_alone(self):
        self.assertFalse(self.ask([MAC], messages=())[0])

    def test_nothing_failed(self):
        self.assertFalse(self.ask([LINUX])[0])

    def test_it_stops_after_the_last_try(self):
        self.assertTrue(self.ask([MAC], attempt=mr.MAX_ATTEMPTS - 1)[0])
        self.assertFalse(self.ask([MAC], attempt=mr.MAX_ATTEMPTS)[0])

    def test_an_old_commit_or_a_deleted_branch_is_left_alone(self):
        self.assertFalse(self.ask([MAC], newest="def")[0])
        self.assertFalse(self.ask([MAC], newest=None)[0])

    def test_a_run_started_again_by_hand_is_left_alone(self):
        self.assertFalse(self.ask([MAC], status="in_progress")[0])
        self.assertFalse(self.ask([MAC], run_attempt=2)[0])


class Systems(unittest.TestCase):
    CACHE = [{"key": mr.MAC_CACHE + "-arm64-1"}]

    def test_a_pull_request_is_tested_on_all_three(self):
        self.assertIn(mr.MAC, mr.systems("pull_request", [], self.CACHE))

    def test_main_leaves_out_the_mac(self):
        self.assertEqual(mr.systems("push", ["crates/app/src/main.rs"], self.CACHE), mr.SYSTEMS)

    def test_main_uses_a_mac_when_the_cache_needs_saving(self):
        self.assertIn(mr.MAC, mr.systems("push", [], []))
        for changed in ["Cargo.lock", "crates/app/Cargo.toml"]:
            self.assertIn(mr.MAC, mr.systems("push", [changed], self.CACHE))


if __name__ == "__main__":
    unittest.main()
