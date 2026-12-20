#!/usr/bin/env bash
# Phone measurement for a test APK (T-RD-003, T-RD-004). Same steps for every framework.
# Usage: measure.sh <apk> <package> <activity> <out.json>
# Needs exactly one Android phone on adb. Installs only the given test build and removes it at the end.
# Never prints or stores a device identifier. Never touches other apps.
set -euo pipefail
APK=$1; PKG=$2; ACT=$3; OUT=$4
RUNS=${RUNS:-5}
SIZE=$(adb shell wm size | tail -1 | sed 's/.*: //')   # for example 1224x2720
W=${SIZE%x*}; H=${SIZE#*x}
# Bottom tab bar: four tabs at 1/8, 3/8, 5/8, 7/8 of the width, about 95.5 percent down the screen.
Y=$((H * 955 / 1000))
X1=$((W / 8)); X2=$((W * 3 / 8)); X3=$((W * 5 / 8)); X4=$((W * 7 / 8))
mem() { adb shell dumpsys meminfo "$PKG" | awk '/TOTAL PSS:/ {print $3, $6}'; }   # PSS kB, RSS kB
adb uninstall --user 0 "$PKG" >/dev/null 2>&1 || true
adb install --user 0 "$APK" >/dev/null
APK_BYTES=$(adb shell "ls -l \$(pm path $PKG | head -1 | cut -d: -f2)" | awk '{print $5}')
echo '{"package_bytes":'"$APK_BYTES"',"runs":[' > "$OUT"
for r in $(seq 1 "$RUNS"); do
  adb shell am force-stop "$PKG"; sleep 2
  START=$(adb shell am start -W -n "$PKG/$ACT")
  TOTAL=$(echo "$START" | awk '/TotalTime/ {print $2}'); WAIT=$(echo "$START" | awk '/WaitTime/ {print $2}')
  sleep 3
  read -r IDLE_PSS IDLE_RSS < <(mem)
  adb shell dumpsys gfxinfo "$PKG" reset >/dev/null
  PEAK_PSS=$IDLE_PSS; PEAK_RSS=$IDLE_RSS
  for round in 1 2 3 4; do            # 4 rounds x 5 cycles x 4 tabs = 80 taps
    adb shell "for i in 1 2 3 4 5; do input tap $X2 $Y; input tap $X3 $Y; input tap $X4 $Y; input tap $X1 $Y; done"
    read -r P R < <(mem)
    [ "$P" -gt "$PEAK_PSS" ] && PEAK_PSS=$P
    [ "$R" -gt "$PEAK_RSS" ] && PEAK_RSS=$R
  done
  G=$(adb shell dumpsys gfxinfo "$PKG" | awk '/Total frames rendered/ {f=$4} /Janky frames:/ {j=$3} /50th percentile/ {a=$3} /90th percentile/ {b=$3} /95th percentile/ {c=$3} END {print f, j, a, b, c}')
  read -r FR JK P50 P90 P95 <<<"$G"
  [ "$r" -gt 1 ] && echo ',' >> "$OUT"
  echo '{"run":'"$r"',"cold_total_ms":'"$TOTAL"',"cold_wait_ms":'"$WAIT"',"idle_pss_kb":'"$IDLE_PSS"',"idle_rss_kb":'"$IDLE_RSS"',"peak_pss_kb":'"$PEAK_PSS"',"peak_rss_kb":'"$PEAK_RSS"',"frames":'"${FR:-0}"',"janky":"'"${JK:-}"'","frame_p50":"'"${P50:-}"'","frame_p90":"'"${P90:-}"'","frame_p95":"'"${P95:-}"'"}' >> "$OUT"
done
echo ']}' >> "$OUT"
adb shell am force-stop "$PKG"
adb uninstall --user 0 "$PKG" >/dev/null
echo "done: $OUT"
