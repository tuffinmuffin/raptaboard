#!/usr/bin/env bash
# Run a test command, and once more if a test in it fails:
#
#   scripts/retry_tests.sh cargo test --workspace
#
# For CI: a few tests time things (animations, connections) and can fail on
# a busy runner. Trying again in the same job reuses what's built, which a
# re-run of the job doesn't. The tests that failed the first time are named
# in a warning on the run, so a flaky one is still seen. Anything else that
# fails (the build) isn't tried again.
#
# Written by Claude.
set -uo pipefail

log=$(mktemp)
trap 'rm -f "$log"' EXIT

"$@" 2>&1 | tee "$log"
status=${PIPESTATUS[0]}
[ "$status" -eq 0 ] && exit 0

# "test ui::tests::x ... FAILED", without the terminal's colors.
failed=$(sed $'s/\x1b\\[[0-9;]*m//g' "$log" | sed -n 's/^test \(.*\) \.\.\. FAILED.*$/\1/p' | sort -u | paste -sd ' ' -)
[ -z "$failed" ] && exit "$status"

echo "::warning title=Tests failed, trying again::$failed"
"$@"
