#!/bin/sh
# Cargo starts every program through this script on a Mac (see .cargo/config.toml).
# One heavy thing at a time on the whole Mac: a test program waits in the same queue as every build of
# every project (~/.cargo/antre.lock, skill rust-optimizer). With `rust-queue.sh test` or `cargoq test` the
# whole command has the queue already, and the program starts at once. It runs with three threads, at a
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
export RUST_TEST_THREADS="${REEVE_TEST_THREADS:-3}"
queue="$HOME/.cargo/antre.lock"
[ -d "$HOME/.cargo" ] || queue=/tmp/antre.lock

# Is the cargo that started us in the queue already? Then waiting for the queue would be waiting for ourselves.
in_queue() {
  [ -n "$REEVE_HAS_QUEUE" ] && return 0
  p=$PPID
  while [ "${p:-1}" -gt 1 ]; do
    case "$(/bin/ps -o command= -p "$p")" in
      "/usr/bin/lockf "*antre.lock* | "lockf "*antre.lock*) return 0 ;;
    esac
    p=$(/bin/ps -o ppid= -p "$p" | tr -d ' ')
  done
  return 1
}

if [ -z "$REEVE_TEST_SSD" ]; then
  /sbin/mount | grep -q " on $disk " || /usr/bin/lockf -k -s -t 30 "$HOME/.cargo/reeve-test-disk.lock" "$0" --make-disk
  # Another program that also writes there must not make a test fail: at least 50 MB free.
  free=$(/bin/df -m "$disk" 2>/dev/null | awk -v d="$disk" '$NF == d { print $4 }')
  [ "${free:-0}" -ge 50 ] && export TMPDIR="$disk/"
fi

# The system scans a new program before its first run, seconds to a minute. Listing the tests starts the
# program and runs none of them, so the scan is over before we take our place and nobody waits for it.
"$1" --list >/dev/null 2>&1

# A program that hangs is ended after 10 minutes (the longest takes about two): it must not stop the others.
set -- /usr/bin/perl -e 'alarm shift; exec @ARGV' 600 /usr/bin/nice -n 10 "$@"
in_queue && exec "$@"
# -k keeps the queue file, so two waiting programs can never hold two different files. After 15 minutes
# of waiting the test runs anyway.
/usr/bin/lockf -k -s -t 900 "$queue" "$@"
code=$?
[ "$code" -eq 75 ] && exec "$@"
exit "$code"
