#!/usr/bin/env bash
# Tap-to-response measurement for the Tauri 2 spike on a phone (T-RD-004).
# Usage: tauri-tap.sh <apk> <out.json>
# The apk must be the spike build with the "Test build only: skip sign-in" button, built with
# cleartext allowed for localhost (see spikes/t-rd-004-tauri/README note in findings/tauri-spike.md).
# Needs exactly one Android phone on adb. Installs only the given test build and removes it at the end.
# Never prints or stores a device identifier. Never touches other apps.
#
# What it measures: the page logs, for each tap on Explain first / Back, the milliseconds from the
# click event to the next animation frame (handler_ms), and from the system event time stamp to
# that frame (event_ms). The lines reach logcat through the app's local mock API (stdout).
# This is tap-to-first-frame inside the page. It does not include the time the screen takes to show it.
set -euo pipefail
APK=$1; OUT=$2
PKG=app.reeve.spike.tauri; ACT=.MainActivity
RUNS=${RUNS:-5}; PAIRS=${PAIRS:-20}      # 20 pairs = 40 taps per run
rect() { adb logcat -d | grep "REEVE_RECT id=$1 " | tail -1 | sed -E 's/.* x=([0-9]+) y=([0-9]+) .*/\1 \2/'; }
adb uninstall --user 0 "$PKG" >/dev/null 2>&1 || true
adb install --user 0 "$APK" >/dev/null
echo '{"runs":[' > "$OUT"
ALL=$(mktemp)
for r in $(seq 1 "$RUNS"); do
  adb shell am force-stop "$PKG"; sleep 2
  adb logcat -c
  adb shell am start -W -n "$PKG/$ACT" >/dev/null; sleep 3
  read -r BX BY < <(rect bench-btn)
  adb shell input tap "$BX" "$BY"; sleep 2
  read -r EX EY < <(rect btn-explain)
  adb shell input tap "$EX" "$EY"; sleep 1
  read -r KX KY < <(rect btn-back)
  adb shell input tap "$KX" "$KY"; sleep 1
  adb logcat -c
  adb shell dumpsys gfxinfo "$PKG" reset >/dev/null
  adb shell "for i in \$(seq 1 $PAIRS); do input tap $EX $EY; sleep 0.3; input tap $KX $KY; sleep 0.3; done"
  sleep 1
  adb logcat -d | grep "REEVE_TAP " | sed -E 's/.*handler_ms=([0-9.]+) event_ms=([0-9.]+).*/\1 \2/' > "$ALL.$r"
  N=$(wc -l < "$ALL.$r" | tr -d ' ')
  H50=$(cut -d' ' -f1 "$ALL.$r" | sort -n | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}')
  H95=$(cut -d' ' -f1 "$ALL.$r" | sort -n | awk '{a[NR]=$1} END {print a[int(NR*0.95+0.5)]}')
  E50=$(cut -d' ' -f2 "$ALL.$r" | sort -n | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}')
  E95=$(cut -d' ' -f2 "$ALL.$r" | sort -n | awk '{a[NR]=$1} END {print a[int(NR*0.95+0.5)]}')
  read -r PSS < <(adb shell dumpsys meminfo "$PKG" | awk '/TOTAL PSS:/ {print $3}')
  G=$(adb shell dumpsys gfxinfo "$PKG" | awk '/Total frames rendered/ {f=$4} /Janky frames:/ {j=$3} /50th percentile/ {a=$3} /95th percentile/ {c=$3} END {print f, j, a, c}')
  read -r FR JK P50 P95 <<<"$G"
  [ "$r" -gt 1 ] && echo ',' >> "$OUT"
  echo '{"run":'"$r"',"taps_logged":'"$N"',"handler_ms_p50":"'"${H50:-}"'","handler_ms_p95":"'"${H95:-}"'","event_ms_p50":"'"${E50:-}"'","event_ms_p95":"'"${E95:-}"'","pss_kb":'"${PSS:-0}"',"frames":'"${FR:-0}"',"janky":"'"${JK:-}"'","frame_p50":"'"${P50:-}"'","frame_p95":"'"${P95:-}"'"}' >> "$OUT"
done
echo ']}' >> "$OUT"
# Pooled numbers over all runs
cat "$ALL".* | cut -d' ' -f1 | sort -n | awk '{a[NR]=$1} END {printf "pooled handler_ms n=%d p50=%s p95=%s max=%s\n", NR, a[int((NR+1)/2)], a[int(NR*0.95+0.5)], a[NR]}'
cat "$ALL".* | cut -d' ' -f2 | sort -n | awk '{a[NR]=$1} END {printf "pooled event_ms   n=%d p50=%s p95=%s max=%s\n", NR, a[int((NR+1)/2)], a[int(NR*0.95+0.5)], a[NR]}'
rm -f "$ALL" "$ALL".*
adb shell am force-stop "$PKG"
adb uninstall --user 0 "$PKG" >/dev/null
