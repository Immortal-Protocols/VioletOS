#!/bin/sh
# Every run behind docs/open-runtime-instances.md, in the order they were taken.
# Resumable: a run whose JSON is already in data/ is skipped. Each boot takes
# the shared heavy-job lock (harness.py); the images come from build.sh.
set -e
cd "$(dirname "$0")/../.."
D=data/open-runtime-instances
H="python3 tools/measure_rt/harness.py run"
ALL=1,2,3,4,6,8,12
# 1. Pure profile, TCG with icount and the plugin: instruction counts, which the Mac's load does not change.
$H --profile pure --counts $ALL --states idle,one,mix --repeats 2 --mode icount --ondemand --out $D/pure-icount
# 2. Moto G Pure profile, Apple's hypervisor: wall times, speed, on demand.
$H --profile pure --counts $ALL --states idle,one,mix --repeats 3 --bench --ondemand --out $D/pure
# 3. Moto G Play profile, the same.
$H --profile play --counts $ALL --states idle,one,mix --repeats 3 --bench --ondemand --out $D/play
# 4. Pure profile with 32 app slots: the slot limit raised.
$H --profile pure32 --counts 8,12 --states one,mix --repeats 3 --bench --ondemand --out $D/pure32
# 5. Contention in the shared services: rtbench in every runtime at once (32 slots, so each fork has one).
$H --profile pure32 --counts 1,2,4,8,12 --states idle --repeats 3 --contend --out $D/pure32-contend
