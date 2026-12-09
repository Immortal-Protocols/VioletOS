#!/usr/bin/env bash
# Runs a named shard of the Runtime Kani proof suite (or verifies that all
# shards together cover 100% of `#[kani::proof]` harnesses in `proofs.rs`).
set -euo pipefail

SHARD="${1:-all}"
JOBS="${KANI_JOBS:-4}"

KANI_FLAGS=(
  -Z stubbing
  -Z unstable-options
  --no-assertion-reach-checks
  -j "$JOBS"
  --output-format terse
)
CBMC_FLAGS=(
  --cbmc-args
  --max-field-sensitivity-array-size 7
)

shard_patterns() {
  case "$1" in
    core-sub)
      printf '%s\n' \
        proofs::display_shows_only_the_presenter \
        proofs::storage_regions_are_private \
        proofs::generator_validity_and_coverage \
        proofs::generator_completeness \
        proofs::worker_step_keeps_policy \
        proofs::startup_establishes_invariant \
        proofs::startup_step_keeps_policy \
        proofs::non_apps_are_refused \
        proofs::other_ops_are_invalid \
        proofs::subscribe::
      ;;
    forget)
      printf '%s\n' proofs::forget::
      ;;
    get)
      printf '%s\n' proofs::get::
      ;;
    execute)
      printf '%s\n' proofs::execute::
      ;;
    poll-a)
      printf '%s\n' \
        proofs::poll::launcher \
        proofs::poll::stopwatch \
        proofs::poll::wifi \
        proofs::poll::app11 \
        proofs::poll::files_bridge
      ;;
    poll-b)
      printf '%s\n' \
        proofs::poll::app12 \
        proofs::poll::app13 \
        proofs::poll::app14 \
        proofs::poll::open_apps
      ;;
    *)
      echo "unknown shard: $1" >&2
      exit 2
      ;;
  esac
}

ALL_SHARDS=(core-sub forget get execute poll-a poll-b)

check_coverage() {
  local listed
  listed=$(cargo kani list -Z stubbing | grep -oE 'proofs::[A-Za-z0-9_:]+' | sort -u)
  if [ -z "$listed" ]; then
    echo "ERROR: cargo kani list returned no proofs::* harnesses" >&2
    exit 1
  fi
  local covered=""
  for s in "${ALL_SHARDS[@]}"; do
    while IFS= read -r pat; do
      [ -z "$pat" ] && continue
      local matched
      if [[ "$pat" == *"::" ]]; then
        matched=$(printf '%s\n' "$listed" | grep -F "$pat" || true)
      else
        matched=$(printf '%s\n' "$listed" | grep -Fx "$pat" || true)
      fi
      if [ -z "$matched" ]; then
        echo "ERROR: shard '$s' selector '$pat' matched zero harnesses" >&2
        exit 1
      fi
      covered+=$'\n'"$matched"
    done < <(shard_patterns "$s")
  done
  local covered_uniq
  covered_uniq=$(printf '%s\n' "$covered" | sed '/^$/d' | sort -u)
  local missing
  missing=$(comm -23 <(printf '%s\n' "$listed") <(printf '%s\n' "$covered_uniq"))
  if [ -n "$missing" ]; then
    echo "ERROR: harnesses not covered by any CI shard:" >&2
    printf '  %s\n' $missing >&2
    exit 1
  fi
  local total
  total=$(printf '%s\n' "$listed" | wc -l | tr -d ' ')
  echo "Shard coverage OK: all $total harnesses covered across ${#ALL_SHARDS[@]} shards."
}

if [ "$SHARD" = "check" ]; then
  check_coverage
  exit 0
fi

if [ "$SHARD" = "all" ]; then
  exec cargo kani "${KANI_FLAGS[@]}" "${CBMC_FLAGS[@]}"
fi

if [ "$SHARD" = "core-sub" ]; then
  check_coverage
fi

args=()
while IFS= read -r pat; do
  [ -z "$pat" ] && continue
  if [[ "$pat" == *"::" ]]; then
    args+=(--harness "$pat")
  else
    args+=(--harness "$pat")
  fi
done < <(shard_patterns "$SHARD")

exec cargo kani "${KANI_FLAGS[@]}" "${args[@]}" "${CBMC_FLAGS[@]}"
