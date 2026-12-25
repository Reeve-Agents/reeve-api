#!/bin/sh
# Cargo starts every program through this script on a Mac (see .cargo/config.toml).
# Test programs wait for their turn, one at a time for the whole computer, in every worktree, at a
# lower priority than the apps in front. The result and the output of the test stay the same.
# Everything else (cargo run, a test started by another test) starts at once.
# REEVE_NO_TURN=1 switches all of it off, REEVE_TEST_SSD=1 only the disk in memory (below).

# The tests write thousands of small files and wait each time until the SSD has really stored them: ten
# tests took 13 seconds on the SSD and half a second in memory (2026-12-26). So their temporary folder is
# a small disk in memory. It is made when needed, takes only what is written, does not show in Finder and
# is gone after a restart; `diskutil eject /Volumes/ReeveTests` removes it. Without it the tests run as before.
disk=/Volumes/ReeveTests
make_disk() {
  /sbin/mount | grep -q " on $disk " && return 0
  dev=$(/usr/bin/hdiutil attach -nomount ram://524288 2>/dev/null | tr -d ' \t') || return 1 # 256 MB at most; a full run used 5
  /usr/sbin/diskutil erasevolume APFS ReeveTests "$dev" >/dev/null 2>&1 &&
    vol=$(/sbin/mount | sed -n "s# on $disk .*##p") &&
    /usr/sbin/diskutil unmount "$vol" >/dev/null 2>&1 &&
    /usr/sbin/diskutil mount -mountOptions nobrowse "$vol" >/dev/null 2>&1 && return 0
  /usr/bin/hdiutil detach "$dev" -force >/dev/null 2>&1
  return 1
}
if [ "$1" = --make-disk ]; then make_disk; exit; fi

case "$1" in
  */deps/*) ;;
  *) exec "$@" ;;
esac
[ -n "$REEVE_NO_TURN" ] && exec "$@"
[ -x /usr/bin/lockf ] || exec "$@"
export REEVE_NO_TURN=1
# The same folder for everybody, also for a program that was started with another TMPDIR.
shared=$(/usr/bin/getconf DARWIN_USER_TEMP_DIR 2>/dev/null) || shared=/tmp/
turn="${shared}reeve-test-turn.lock"

if [ -z "$REEVE_TEST_SSD" ]; then
  /sbin/mount | grep -q " on $disk " || /usr/bin/lockf -k -s -t 30 "${shared}reeve-test-disk.lock" "$0" --make-disk
  # Another program that also writes there must not make a test fail: at least 50 MB free.
  free=$(/bin/df -m "$disk" 2>/dev/null | awk -v d="$disk" '$NF == d { print $4 }')
  [ "${free:-0}" -ge 50 ] && export TMPDIR="$disk/"
fi

# The system scans a new program before its first run, seconds to a minute. Listing the tests starts the
# program and runs none of them, so the scan is over before we take the turn and nobody waits for it.
"$1" --list >/dev/null 2>&1

# -k keeps the lock file, so two waiting programs can never hold two different files.
# A program that hangs is ended after 10 minutes (the longest takes about two), and after 5 minutes of
# waiting a test runs anyway: a stuck program must not stop the others.
set -- /usr/bin/perl -e 'alarm shift; exec @ARGV' 600 /usr/bin/nice -n 10 "$@"
/usr/bin/lockf -k -s -t 300 "$turn" "$@"
code=$?
[ "$code" -eq 75 ] && exec "$@"
exit "$code"
