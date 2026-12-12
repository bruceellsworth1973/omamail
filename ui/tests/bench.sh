#!/usr/bin/env bash
# Both halves of the benchmark, one after the other.
#
# The QML column is the one that matters — the shell runs that engine, not
# node's — so this is worth running on the machine the shell runs on rather
# than wherever the code was written.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

node ui/tests/bench_node.js

runtime=""
for candidate in qml6 qml /usr/lib/qt6/bin/qml; do
  if command -v "$candidate" >/dev/null 2>&1; then
    runtime=$candidate
    break
  fi
done

if [[ -z $runtime ]]; then
  printf '\nNo qml runtime on PATH: install qt6-declarative.\n' >&2
  exit 1
fi

printf '\n'
export QT_FORCE_STDERR_LOGGING=1
"$runtime" ui/tests/bench_html.qml
