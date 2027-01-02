#!/usr/bin/env bash
# Runs the Kani proofs of this crate and checks each outcome against what the
# sources say: a proof passes, unless the line above its `#[kani::proof]`
# block says `// KNOWN FAILURE: ...`, and then it must fail. So a fault that
# gets fixed without its mark being removed is reported too.
#
# Usage: run.sh [all|parsers|parsers-a|parsers-b|parsers-c|rules]
# parsers-a, -b and -c are `parsers` in three parts that take about equally
# long, for CI; what the first two do not name is in the third.
# KANI_JOBS=N runs N proofs at a time (default 1).
set -uo pipefail
cd "$(dirname "$0")"

PART="${1:-all}"
JOBS="${KANI_JOBS:-1}"
PART_A=(src/kani_inflate.rs src/kani_shm_ring.rs)
PART_B=(src/kani_cmsg.rs src/kani_decode.rs src/kani_bundle.rs)
case "$PART" in
  parsers) FILES=(src/kani_*.rs) ;;
  parsers-a) FILES=("${PART_A[@]}") ;;
  parsers-b) FILES=("${PART_B[@]}") ;;
  parsers-c)
    FILES=()
    for f in src/kani_*.rs; do
      case " ${PART_A[*]} ${PART_B[*]} " in *" $f "*) ;; *) FILES+=("$f") ;; esac
    done ;;
  rules)   FILES=(src/rules_*.rs) ;;
  all)     FILES=(src/kani_*.rs src/rules_*.rs) ;;
  *) echo "usage: run.sh [all|parsers|parsers-a|parsers-b|parsers-c|rules]" >&2; exit 2 ;;
esac

# Harness names of the chosen files, and those marked as known failures.
names() { # $1 = 1 for known failures only
  awk -v only="$1" '
    /\/\/ KNOWN FAILURE/ { known = 1 }
    /^[[:space:]]*#\[kani::proof/ { proof = 1 }
    proof && /^[[:space:]]*(pub )?fn [a-z0-9_]+/ {
      n = $0; sub(/^[[:space:]]*(pub )?fn /, "", n); sub(/[^a-z0-9_].*/, "", n)
      if (!only || known) print n
      proof = 0; known = 0
    }' "${FILES[@]}" | sort
}
ALL=$(names 0)
KNOWN=$(names 1)

ARGS=()
for n in $ALL; do ARGS+=(--harness "$n"); done
OUT=$(mktemp)
cargo kani -Z unstable-options -j "$JOBS" --output-format terse "${ARGS[@]}" \
  ${KANI_TARGET_DIR:+--target-dir "$KANI_TARGET_DIR"} 2>&1 | tee "$OUT" | grep -E "^(Verification failed for|Complete|error)" || true

FAILED=$(sed -n 's/^Verification failed for - //p' "$OUT" | sed 's/.*:://' | sort)
TOTAL=$(sed -n 's/^Complete - .* \([0-9][0-9]*\) total\.$/\1/p' "$OUT")
rm -f "$OUT"

status=0
if [ "${TOTAL:-0}" != "$(echo "$ALL" | wc -l | tr -d ' ')" ]; then
  echo "run.sh: Kani ran ${TOTAL:-0} proofs, the sources have $(echo "$ALL" | wc -l | tr -d ' ')"; status=1
fi
NEW=$(comm -23 <(echo "$FAILED") <(echo "$KNOWN") | sed '/^$/d')
FIXED=$(comm -13 <(echo "$FAILED") <(echo "$KNOWN") | sed '/^$/d')
[ -n "$NEW" ] && { echo "run.sh: failed, and not marked KNOWN FAILURE:"; echo "$NEW" | sed 's/^/  /'; status=1; }
[ -n "$FIXED" ] && { echo "run.sh: marked KNOWN FAILURE, but passes (remove the mark):"; echo "$FIXED" | sed 's/^/  /'; status=1; }
[ $status = 0 ] && echo "run.sh: $TOTAL proofs as expected ($(echo "$KNOWN" | sed '/^$/d' | wc -l | tr -d ' ') known failures)"
exit $status
