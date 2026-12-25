#!/bin/sh
# One Rust build at a time on this Mac, for all projects together (Hans, 2026-12-26).
#   scripts/dev/rust-queue.sh --who                 who is building or testing now, and who holds the queue
#   scripts/dev/rust-queue.sh check -p reeve-app    wait for a turn, then run cargo with these words
#   scripts/dev/rust-queue.sh test -p reeve-app --test all who_paid::
# Use it for check, clippy, build and test. Never for cargo run or a server: a running program would
# keep the queue. It uses three compiler jobs and three test threads: OpenBot, the browser and the screen
# already take about 30% of the ten cores, and all of it together should stay near 60%
# (CARGO_BUILD_JOBS and REEVE_TEST_THREADS change that for one command).
# The queue file is shared with the other projects of this Mac. A build that does not use the queue is
# seen by its compiler, and we wait for it too, at most REEVE_QUEUE_WAIT seconds (300).
queue="$HOME/.cargo/antre.lock"

folder() { lsof -a -p "$1" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p' | sed "s#^$HOME/##"; }

who() {
  found=0
  for p in $(pgrep -x cargo); do
    found=1
    what=testing
    pgrep -P "$p" -x 'rustc|clippy-driver' >/dev/null 2>&1 && what=compiling
    printf '%s for %s in %s: cargo %s\n' "$what" "$(ps -o etime= -p "$p" | tr -d ' ')" "$(folder "$p")" \
      "$(ps -o args= -p "$p" | cut -d' ' -f2- | cut -c1-80)"
  done
  [ "$found" = 0 ] && echo "no Rust build is running"
  if [ -e "$queue" ] && ! /usr/bin/lockf -k -s -t 0 "$queue" true; then echo "the queue is taken"; else echo "the queue is free"; fi
}

# Runs inside the queue. Every compiler that runs now belongs to a build outside the queue.
wait_for_others() {
  left="${REEVE_QUEUE_WAIT:-300}"; told=0; quiet=0
  while [ "$left" -gt 0 ]; do
    p=$(pgrep -x 'rustc|clippy-driver' | head -1)
    if [ -z "$p" ]; then
      # A build has short gaps between two compiler runs: believe it only the second time.
      quiet=$((quiet + 1)); [ "$quiet" -ge 2 ] && return 0
    else
      quiet=0
      [ "$told" = 0 ] && { echo "rust-queue: waiting for a build outside the queue: $(folder "$p")" >&2; told=1; }
    fi
    sleep 1; left=$((left - 1))
  done
  echo "rust-queue: waited long enough, building anyway" >&2
}

case "$1" in
  "") sed -n '2,12p' "$0"; exit 2 ;;
  --who) who; exit 0 ;;
  --inside)
    shift
    wait_for_others
    export REEVE_HAS_QUEUE=1 CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
    exec cargo "$@"
    ;;
  run) echo "rust-queue: build first, then use plain cargo run; a running program would keep the queue" >&2; exit 2 ;;
esac
# GitHub and other computers have no shared queue.
[ -x /usr/bin/lockf ] && [ "$(uname)" = Darwin ] || exec cargo "$@"
/usr/bin/lockf -k -s -t 0 "$queue" true || { echo "rust-queue: waiting for my turn" >&2; who >&2; }
# These three come from the program that calls us and would rebuild libraries for nothing.
exec env -u CPATH -u LIBRARY_PATH -u SDKROOT /usr/bin/lockf -k "$queue" "$0" --inside "$@"
