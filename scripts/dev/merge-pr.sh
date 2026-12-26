#!/bin/sh
# The only way a PR gets onto main from this Mac (docs/runbooks/worker-checks.md).
#   scripts/dev/merge-pr.sh 571
# Four times in one night two PRs were green alone and red together, because GitHub checks a PR with the
# main of that moment, not with the main it lands on (2026-12-26). So this script
#   1. waits for a green "check" on the last commit of the PR;
#   2. fetches main; when main has moved since the PR took it in, makes the merged tree in ../wt-merge,
#      compiles all of it (scripts/dev/rust-queue.sh) and runs the tests of the screens, when either side
#      touched them; when main moved again meanwhile, once more;
#   3. squash-merges exactly that commit, never in another way;
#   4. looks at the run on main until its Rust step is through, and says when it is red.
# One merge at a time: ~/.cargo/reeve-merge.lock, held from the last fetch to the merge.
# It ends with 0: merged and main is green; 1: not merged, with one line that says why; 3: merged, and main
# is red or not known: repair that before new work.
R=Reeve-Agents/reeve-api
lock="$HOME/.cargo/reeve-merge.lock"
poll="${REEVE_MERGE_POLL:-15}"

inside=; [ "$1" = --inside ] && { inside=1; shift; }
n="$1"
case "$n" in ''|*[!0-9]*) sed -n '2,15p' "$0"; exit 2 ;; esac
me=$(cd "$(dirname "$0")" && pwd -P)/merge-pr.sh
root=$(git -C "$(dirname "$me")" rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
home=$(cd "$(git rev-parse --git-common-dir)/.." && pwd -P)
tree=$(dirname "$home")/wt-merge

say() { echo "merge-pr #$n: $*"; }
no() { say "not merged: $*"; exit 1; }
short() { git rev-parse --short "$1"; }

# state, draft, base, mergeable, last commit, and what "check" says about that commit.
look() {
  line=$(gh pr view "$n" -R $R --json state,isDraft,baseRefName,mergeable,headRefOid,statusCheckRollup --jq '
    [.state, (.isDraft|tostring), .baseRefName, .mergeable, .headRefOid,
     ([.statusCheckRollup[] | select(.name=="check")] | sort_by(.startedAt) | last
      | if . == null then "none" elif .status != "COMPLETED" then "running" else .conclusion end)]
    | join(" ")') || return 1
  read -r state draft base mergeable head check <<END
$line
END
}

may() {
  [ "$state" = OPEN ] || no "it is $state"
  [ "$draft" = false ] || no "it is a draft"
  [ "$base" = main ] || no "it goes to $base, not to main"
  [ "$mergeable" != CONFLICTING ] || no "it has a conflict with main; merge main into it and push"
}

wait_for_green() {
  left=240; told=0
  while :; do
    if look; then
      may
      case "$check" in
        SUCCESS) return 0 ;;
        running|none) [ $told = 1 ] || { say "waiting for \"check\" on $(echo "$head" | cut -c1-8)"; told=1; } ;;
        *) no "\"check\" ended with $check on $(echo "$head" | cut -c1-8)" ;;
      esac
    fi
    left=$((left - 1)); [ $left -gt 0 ] || no "\"check\" did not end in time"
    sleep "$poll"
  done
}

# Runs a step with its words in a file. When it fails, its first error is the reason.
step() {
  what="$1"; shift
  log=$(mktemp "${TMPDIR:-/tmp}/reeve-merge-$n.XXXXXX")
  (cd "$tree" && "$@") >"$log" 2>&1 && { rm -f "$log"; return 0; }
  no "$what with main $(short "$main"): $(grep -m1 -E '^ *(error|FAIL|Error)' "$log" | cut -c1-200) (all of it: $log)"
}

# Are the packages in this folder the ones of the package-lock.json of the merged tree? npm writes down
# what it installed; every package must be there in the version of the lock.
has_packages() {
  [ -x "$1/node_modules/.bin/vitest" ] && node -e '
    const { readFileSync } = require("node:fs");
    const read = (file) => JSON.parse(readFileSync(file, "utf8")).packages;
    const [want, have] = process.argv.slice(1).map(read);
    const fits = ([name, p]) => !name || p.link || !name.startsWith("node_modules/") ||
      (have[name] ? have[name].version === p.version : p.optional === true);
    process.exit(Object.entries(want).every(fits) ? 0 : 1);
  ' "$tree/package-lock.json" "$1/node_modules/.package-lock.json" 2>/dev/null
}

# The packages of the screens come from a folder that has them: yours, or any other worktree. Nothing is
# installed, and nothing is written there.
link_packages() {
  [ -d "$tree/node_modules" ] && [ ! -L "$tree/node_modules" ] && return 0
  from=$({ echo "$root"; git worktree list --porcelain | sed -n 's/^worktree //p'; } | while IFS= read -r folder; do
    [ "$folder" != "$tree" ] && has_packages "$folder" && { echo "$folder"; break; }
  done)
  [ -n "$from" ] || no "no worktree has the packages of its package-lock.json; one needs npm ci"
  ln -sfn "$from/node_modules" "$tree/node_modules"
}

# Does the PR still hold together with this main? Nothing to do when it has all of it already.
fits() {
  since=$(git merge-base "$main" "$head") || no "it has nothing in common with main"
  [ "$since" = "$main" ] && return 0
  touched=$(git diff --name-only "$since" "$main"; git diff --name-only "$since" "$head")
  # Without a commit of its own on any branch: this tree is only looked at.
  new=$(git merge-tree --write-tree "$main" "$head" 2>/dev/null) || no "it has a conflict with main; merge main into it and push"
  made=$(git -c user.name=merge-pr -c user.email=merge-pr@localhost commit-tree "$new" -p "$main" -p "$head" -m "PR $n on main") || exit 1
  rust=; screens=
  echo "$touched" | grep -qE '^(crates/|Cargo\.|rust-toolchain|\.cargo/)' && rust=1
  echo "$touched" | grep -qE '^(apps/owner/|crates/reeve-app/api/|package(-lock)?\.json)' && screens=1
  [ -n "$rust$screens" ] || return 0
  if [ -e "$tree" ]; then
    # Only this script uses that folder; what a run that was cut off left there goes.
    [ "$(git -C "$tree" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" = "$home/.git" ] &&
      [ "$(git -C "$tree" rev-parse --show-toplevel)" = "$tree" ] || no "$tree is not a worktree of this repository"
    git -C "$tree" reset -q --hard && git -C "$tree" checkout -q --detach "$made" || no "$tree cannot be used"
  else
    say "making $tree once; its first compile takes some minutes"
    git worktree add -q --detach "$tree" "$made" || no "$tree cannot be made"
  fi
  # All crates: a change of a type breaks the crates that use it, not only its own.
  [ -z "$rust" ] || step "does not compile" scripts/dev/rust-queue.sh check --workspace --all-targets --locked
  if [ -n "$screens" ]; then
    link_packages
    step "the screens fail" node_modules/.bin/vitest run apps/owner
  fi
  say "fits main $(short "$main")${rust:+, compiled}${screens:+, screens tested}"
}

land() {
  tried=0; tested=; new=
  while :; do
    git fetch -q origin +refs/heads/main:refs/remotes/origin/main "refs/pull/$n/head" || no "GitHub cannot be reached"
    main=$(git rev-parse origin/main)
    look || no "GitHub cannot be reached"
    may
    [ "$check" = SUCCESS ] || no "it has a newer commit without a green \"check\""
    [ "$main $head" = "$tested" ] && break
    tried=$((tried + 1)); [ $tried -le 5 ] || no "main moves faster than it can be compiled"
    fits
    tested="$main $head"
  done
  title=$(gh pr view "$n" -R $R --json title --jq .title) && [ -n "$title" ] || no "GitHub cannot be reached"
  gh pr merge "$n" -R $R --squash --match-head-commit "$head" --subject "$title (#$n)" \
    --body "Co-authored-by: OpenBot <335604065+openbotgit[bot]@users.noreply.github.com>" || no "GitHub refused"
}

# The run on main for this commit, until its Rust step is through.
watch() {
  oid=$(gh pr view "$n" -R $R --json state,mergeCommit --jq '.mergeCommit.oid // empty')
  [ -n "$oid" ] || { say "GitHub does not say it is merged; look at the PR"; exit 3; }
  say "merged as $(echo "$oid" | cut -c1-8); looking at main"
  left=120
  while [ $left -gt 0 ]; do
    id=$(gh run list -R $R --branch main --commit "$oid" --workflow CI --json databaseId --jq '.[0].databaseId // empty')
    if [ -n "$id" ]; then
      line=$(gh run view "$id" -R $R --json conclusion,jobs --jq '[.jobs[].steps[]] as $s
        | [.conclusion, ([$s[] | select(.name | startswith("Run cargo test --workspace")) | .conclusion][0] // ""),
           ([$s[] | select(.conclusion=="failure") | .name][0] // "")] | join("|")')
      ended=${line%%|*}; rest=${line#*|}; rust=${rest%%|*}; bad=${rest#*|}
      [ -z "$bad" ] || { say "MAIN IS RED since this merge: \"$bad\" failed, run $id. Repair it before new work"; exit 3; }
      [ "$rust" = success ] && { say "main is fine: everything compiles and the Rust tests pass"; exit 0; }
      case "$ended" in
        ''|success) ;;
        *) say "the run on main ended with $ended, run $id; look at it"; exit 3 ;;
      esac
    fi
    left=$((left - 1)); sleep "$poll"
  done
  say "merged, but the run on main did not end in time; look at it"; exit 3
}

if [ -n "$inside" ]; then land; exit 0; fi
wait_for_green
if [ -x /usr/bin/lockf ] && [ -d "$HOME/.cargo" ]; then
  /usr/bin/lockf -k -s -t 0 "$lock" true || say "another merge is on its way, waiting for it"
  /usr/bin/lockf -k "$lock" "$me" --inside "$n" || exit 1
else
  "$me" --inside "$n" || exit 1
fi
watch
