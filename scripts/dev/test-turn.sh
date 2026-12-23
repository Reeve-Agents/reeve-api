#!/bin/sh
# Cargo starts every program through this script on a Mac (see .cargo/config.toml).
# Test programs wait for their turn, one at a time for the whole computer, in every worktree, at a
# lower priority than the apps in front. The result and the output of the test stay the same.
# Everything else (cargo run, a test started by another test) starts at once.
# REEVE_NO_TURN=1 switches it off.
turn="${TMPDIR:-/tmp}/reeve-test-turn.lock"
case "$1" in
  */deps/*) ;;
  *) exec "$@" ;;
esac
[ -n "$REEVE_NO_TURN" ] && exec "$@"
[ -x /usr/bin/lockf ] || exec "$@"
export REEVE_NO_TURN=1
# -k keeps the lock file, so two waiting programs can never hold two different files.
# After 2 minutes of waiting the test runs anyway: a stuck program must not stop the others. The
# longest test program takes about 30 seconds.
/usr/bin/lockf -k -s -t 120 "$turn" /usr/bin/nice -n 10 "$@"
code=$?
[ "$code" -eq 75 ] && exec /usr/bin/nice -n 10 "$@"
exit "$code"
