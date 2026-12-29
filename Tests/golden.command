#!/bin/zsh
# File di riferimento prodotti dal codice vero dell'app Swift, con orologio finto.
# Senza argomenti confronta con Tests/golden/expected/ (sessione), expected-shift/ (copia con
# scarto) ed expected-filter/ (copia di filter-source/ con scarto e filtro R-R); con --write li
# aggiorna.
set -euo pipefail
cd "${0:A:h}/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/polarpap-golden.XXXXXX")
trap 'rm -rf "$work"' EXIT

# Sostituisce MacClock con quello finto e toglie @main. Sources/ non cambia:
# si lavora su copie, e se un punto atteso manca lo script si ferma.
awk '
  /^struct MacClock \{$/ {
    skip = 1; found++
    print "enum FakeTime {"
    print "    static let anchorNS: Int64 = 1_790_000_000_123_456_789"
    print "    static let uptimeNS: UInt64 = 5_000_000_000_000"
    print "    nonisolated(unsafe) static var elapsed: Int64 = 0"
    print "    nonisolated(unsafe) static var wallOffset: Int64 = 0"
    print "}"
    print "struct MacClock {"
    print "    let unixAnchorNS = FakeTime.anchorNS"
    print "    let uptimeAnchorNS = FakeTime.uptimeNS"
    print "    func nowNS() -> Int64 { FakeTime.anchorNS + FakeTime.elapsed }"
    print "    static func wallNS() -> Int64 { FakeTime.anchorNS + FakeTime.elapsed + FakeTime.wallOffset }"
    print "    static func continuousNS() -> UInt64 { FakeTime.uptimeNS + UInt64(FakeTime.elapsed) }"
    print "}"
    next
  }
  skip { if (/^\}$/) skip = 0; next }
  { print }
  END { if (found != 1 || skip) { print "MacClock non trovato in SignalCore.swift" > "/dev/stderr"; exit 1 } }
' Sources/SignalCore.swift > "$work/SignalCore.swift"

[[ $(grep -c '^@main struct PolarPAPApp' Sources/PolarPAP.swift) == 1 ]] || { echo "@main non trovato in PolarPAP.swift" >&2; exit 1; }
{ sed 's/^@main struct PolarPAPApp/struct PolarPAPApp/' Sources/PolarPAP.swift; cat Tests/golden/Driver.swift; } > "$work/Golden.swift"

xcrun swiftc -swift-version 5 -parse-as-library -target arm64-apple-macos14.0 -module-cache-path "$work/cache" \
  "$work/SignalCore.swift" Sources/TimeShift.swift Sources/Sessions.swift Sources/AppUI.swift "$work/Golden.swift" \
  -o "$work/golden"

mkdir "$work/out" "$work/got" "$work/got-shift" "$work/got-filter"
session=$(TZ=UTC "$work/golden" Tests/golden/packets.txt "$work/out")
cp "$session"/*.csv "$work/got/"
# I campi che dipendono dal computer non si confrontano.
sed -E 's/^(  "(operating_system|time_zone|utc_offset_at_start_s)" : ).*[^,](,?)$/\1"variabile"\3/' "$session/session.json" > "$work/got/session.json"

# La copia con scarto fatta da TimeShift.swift sulla stessa sessione.
copy=$(TZ=UTC "$work/golden" shift "$session")
cp "$copy"/*.csv "$work/got-shift/"
sed -E 's/^(  "(operating_system|time_zone|utc_offset_at_start_s|time_shift_source_time_zone|time_shift_created_at_unix_ns)" : ).*[^,](,?)$/\1"variabile"\3/' "$copy/session.json" > "$work/got-shift/session.json"

# La copia filtrata, da una piccola sessione sintetica con R-R all'indietro.
cp -R Tests/golden/filter-source "$work/filter-source"
filtered=$(TZ=UTC "$work/golden" filter "$work/filter-source")
cp "$filtered"/*.csv "$work/got-filter/"
sed -E 's/^(  "(time_zone|utc_offset_at_start_s|time_shift_source_time_zone|time_shift_created_at_unix_ns)" : ).*[^,](,?)$/\1"variabile"\3/' "$filtered/session.json" > "$work/got-filter/session.json"

if [[ "${1:-}" == "--write" ]]; then
  rm -rf Tests/golden/expected
  cp -R "$work/got" Tests/golden/expected
  rm -rf Tests/golden/expected-shift
  cp -R "$work/got-shift" Tests/golden/expected-shift
  rm -rf Tests/golden/expected-filter
  cp -R "$work/got-filter" Tests/golden/expected-filter
  echo "Riferimento aggiornato in Tests/golden/expected/, expected-shift/ ed expected-filter/"
else
  diff -r Tests/golden/expected "$work/got"
  diff -r Tests/golden/expected-shift "$work/got-shift"
  diff -r Tests/golden/expected-filter "$work/got-filter"
  echo "PASS: i file dell'app Swift coincidono con expected/, expected-shift/ ed expected-filter/"
fi
