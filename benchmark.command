#!/bin/zsh
set -euo pipefail
usage() {
  print -u2 "Uso: ./benchmark.command [ore] [--keep cartella]"
  print -u2 "Esempio: ./benchmark.command 0.1 --keep ~/Desktop/prova"
  exit 2
}
hours="9"
keep=""
while (( $# > 0 )); do
  case "$1" in
    --keep)
      (( $# >= 2 )) || usage
      keep="${2:a}"
      shift 2 ;;
    -h|--help) usage ;;
    *) hours="$1"; shift ;;
  esac
done
cd "${0:A:h}"
work_dir=$(mktemp -d "${TMPDIR:-/tmp}/polarpap-benchmark.XXXXXX")
trap 'rm -rf "$work_dir"' EXIT
trap 'exit 130' INT TERM
xcrun swiftc -swift-version 5 -O -target arm64-apple-macos14.0 -module-cache-path "$work_dir/cache" Sources/SignalCore.swift Sources/TimeShift.swift Sources/Sessions.swift Tests/Benchmark.swift -o "$work_dir/benchmark"
if [[ -n "$keep" ]]; then
  "$work_dir/benchmark" "$hours" "$work_dir" "$keep"
else
  "$work_dir/benchmark" "$hours" "$work_dir"
fi
