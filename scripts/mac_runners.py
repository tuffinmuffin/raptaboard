#!/usr/bin/env python3
"""Get by with GitHub's few free Macs.

GitHub often has no Mac free. A job then waits about 15 minutes, GitHub
gives up ("The job was not acquired by Runner of type hosted"), and the
whole run counts as failed though nothing was tested. That wait is
GitHub's own: no setting makes it longer (`timeout-minutes` only counts
from when a job has a computer). Two commands help:

    mac_runners.py retry RUN_ID ATTEMPT
        Run a finished run's failed jobs again, if all that went wrong is
        that they never got a computer. A real failure is left alone.
        Used by .github/workflows/retry-mac.yml.

    mac_runners.py systems
        The systems ci.yml tests on, as JSON. Every pull request gets all
        three. A push to main leaves out the Mac, as the pull request just
        tested the same code, unless main has to save a new build cache.

Both ask GitHub through the `gh` program, which needs GH_TOKEN.

Written by Claude.
"""

import json
import os
import subprocess
import sys
from urllib.parse import quote

# With about 15 minutes a try, up to two and a half hours of waiting.
MAX_ATTEMPTS = 10
NO_RUNNER = "was not acquired by Runner"

SYSTEMS = ["ubuntu-latest", "windows-latest"]
MAC = "macos-latest"
# How rust-cache names the Mac test job's build cache (ci.yml's job "test").
MAC_CACHE = "v0-rust-test-Darwin"


def gh(path):
    """What GitHub's API answers for `path`; an error if it says no."""
    done = subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True)
    return json.loads(done.stdout)


def retry_reason(run, attempt, newest_commit, jobs, messages):
    """Whether to run a run's failed jobs again, and why (or why not).

    `run` and `jobs` are as GitHub's API gives them. `newest_commit` is the
    commit its branch or tag is at now, None if that's gone. `messages(id)`
    gives GitHub's messages on one job.
    """
    if run["status"] != "completed" or run["run_attempt"] != attempt:
        return False, "it has been started again already"
    if attempt >= MAX_ATTEMPTS:
        return False, f"it has had {attempt} tries"
    # Starting an old commit's run again would cancel the newer one's.
    if newest_commit != run["head_sha"]:
        return False, "its branch has a newer commit, or is gone"
    failed = [j for j in jobs if j["conclusion"] not in ("success", "skipped", "neutral")]
    if not failed:
        return False, "no job failed"
    for job in failed:
        # A job someone cancelled while it waited has no steps either; only
        # GitHub's message tells the two apart.
        if job["steps"] or not any(NO_RUNNER in m for m in messages(job["id"])):
            return False, f"{job['name']} failed or was cancelled, not just left waiting"
    return True, "no computer was free for " + ", ".join(j["name"] for j in failed)


def retry(repo, run_id, attempt):
    run = gh(f"repos/{repo}/actions/runs/{run_id}")
    jobs = gh(f"repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100")["jobs"]
    try:
        # A fork's pull request has its branch in the fork.
        home = run["head_repository"]["full_name"]
        newest = gh(f"repos/{home}/commits/{quote(run['head_branch'], safe='')}")["sha"]
    except (subprocess.CalledProcessError, TypeError):
        newest = None

    def messages(job_id):
        return [a["message"] or "" for a in gh(f"repos/{repo}/check-runs/{job_id}/annotations")]

    again, why = retry_reason(run, attempt, newest, jobs, messages)
    print(f"{run['name']} on {run['head_branch']}, try {attempt}: ", end="")
    print(("running it again: " if again else "leaving it: ") + why, flush=True)
    if again:
        subprocess.run(["gh", "run", "rerun", str(run_id), "--failed", "--repo", repo], check=True)


def systems(event, changed, caches):
    """The systems to test on.

    `changed` is the files a push changed, `caches` main's saved Mac build
    caches. Pull requests' Mac tests start from main's cache, and only main
    can save it, so main runs them when there's none or the crates changed.
    """
    crates_changed = any(f.split("/")[-1] in ("Cargo.toml", "Cargo.lock") for f in changed)
    if event == "push" and caches and not crates_changed:
        return SYSTEMS
    return [*SYSTEMS, MAC]


def print_systems():
    event = os.environ["GITHUB_EVENT_NAME"]
    changed, caches = [], []
    if event == "push":
        repo = os.environ["GITHUB_REPOSITORY"]
        try:
            compared = gh(f"repos/{repo}/compare/{os.environ['BEFORE']}...{os.environ['GITHUB_SHA']}")
            changed = [f["filename"] for f in compared["files"]]
            caches = gh(f"repos/{repo}/actions/caches?key={MAC_CACHE}&ref=refs/heads/main")["actions_caches"]
        except subprocess.CalledProcessError as error:
            # Not knowing, test on everything.
            print(f"Couldn't ask GitHub: {error.stderr}", file=sys.stderr)
            caches = []
    print(json.dumps(systems(event, changed, caches)))


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["retry", run_id, attempt]:
            retry(os.environ["GITHUB_REPOSITORY"], int(run_id), int(attempt))
        case ["systems"]:
            print_systems()
        case _:
            sys.exit(__doc__)
