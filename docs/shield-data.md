# Violet Shield: real data

Violet Shield's on-device scorer was first trained and measured on generated windows only; it is now also calibrated on the benign runs of one handset. This page describes the pipeline that brings in real traces, how they are scrubbed, where they are kept, that calibration, and what the resulting numbers can and cannot say. The scorer itself is described in [the proof of concept](violet-shield-poc.md).

## Where things stand

- **The shipped model is trained on synthetic windows and the benign runs of one handset.** `make shield-train-tiny` adds the handset corpus below to the synthetic generator's windows (`train_tiny.py --real`); the calibration on it is described under "Calibration on one phone".
- **Real traces, kept off the repository.** `targets/qemu/shield-traces/handset` (ignored by git) is a scrubbed corpus of 111 processes from 43 boots of one Moto G Pure (XT2163DL), November 27 and 28, 2026: Home (43), the Agent (37), Settings (7), Ladybird, Music, bitchat and seven Agent-built apps (under stand-in names). They were rebuilt from the windows the paired Mac scored (below), not recorded whole. The four `qemu-enforce-*.log` processes from one emulator run of the shipped image are there too, with complete records. `make test-unit` replays all of them through the real policy and scorer on the computer that holds them; where the folder is absent (CI, any other clone) those four tests say so and check nothing. The corpus is one person's phone and is not published: the model trained on it (`tools/shield-trainer`, a few hundred bytes of weights) is, and the numbers below are from the computer that has the corpus.
- **These are one person's ordinary use of one phone over two days**, almost all of it Home and the Agent. They say nothing about other people, other apps or other devices.
- **The phone does not store traces.** The collection point is a computer the user owns: the Sentinel sends its records to the paired Mac, whose Violet Agent scores them and keeps every scored window in `shield-verdicts.jsonl`, and `collect.py` scrubs them there before they are written. The phone also scrubs its records before they leave it, unless the owner turns that off (see [On the phone, before the records leave](#on-the-phone-before-the-records-leave)); collecting traces for training needs it off.

The only independent real figure is the held-out boots: 15 processes (one of which, an Agent session, warned under the model before), none of which warned, which leaves the true rate anywhere up to 20% per process (95% confidence). The other 96 processes were used to train or calibrate the model, so "0 of 111" below is an in-sample figure, not a bound. Showing a false-warning rate under 0.13% takes about 3,000 clean, independent runs with none.

## Calibration on one phone

On the handset the scorer warned about the Agent, the app that streams the microphone to the paired Mac through its relay. Scored with the model shipped before (`55fedf7e`), 16 of the 37 Agent processes (whole traces) warned at least once, two of them at the contain level, and 6.8% of the Agent's windows (12,756 of 186,311). Two Settings processes warned as well. Home did not. (The Agent is a core app, so the phone only logged and reported it; a user's app doing the same would have raised Home's warning count.) There were three causes:

1. **Filler made sends.** The Agent writes its own `/tmp` state files four times a second between the sends of its stream. A send added to the send before it only when that was the last event, so every file write split the stream; the writes then left the full window first (they are plain opens), leaving up to 15 separate small sends to one host, which is the generator's C2 beacon. Now a send adds to the last send to the same place also across plain opens ([scorer.rs](../runtime/open/scorer.rs) `Window::add`, [tiny.py](../tools/shield-trainer/tiny.py)): filler neither pushes evidence out nor makes more of it.
2. **Installs looked like writing another app's program.** The Agent stages every program it installs in `/apps/.agent-install`. That write was marked cross-app, which the scorer counts as a write to another app's program (its strongest sign). The installer writing its own staging file is no longer marked ([shield.rs](../runtime/open/shield.rs) `record`, `STAGED_INSTALL`, which is the wire's `STAGED`); anyone else's write there is still refused and marked, and so are the installer's other writes under `/apps` and every read of the staged program. `collect.py` follows the same rule (`cross-app-3`). The Mac's tier-0 rule reported the same write as "write into another app's code", from the path alone; it now skips the image's installer (`agent`, no new-program flag, not marked cross-app) writing that one file ([ShieldWindows.swift](../companion/mac/VioletAgent/Shield/ShieldWindows.swift) `tier0Rule`, tested by `companion/mac/Tests/ShieldTier0.swift` in `make test-unit` on macOS), and still reports every other write under `/apps` that is not the app's own.
3. **The generator had no streaming app.** Nothing in the synthetic benign families ran in the background for hours, reconnected to its relay with backoff, asked STUN servers on ports 3478 and 19302, probed UDP candidates at bare addresses, or talked to a relay named by a long hex id (15 digits saturate a feature). [scenarios.py](../tools/shield-trainer/scenarios.py) now has two hard negatives: `benign_realtime` (that shape, for any app name, with placeholder relay domains) and `benign_refresh` (a widget reconnecting to its own service for hours on an untouched phone, which Home does). So the model does not learn that streaming excuses anything, it also has three new attacks: `attack_exfil_in_stream` (the same stream with a read of another app's data and large sends after it), `attack_c2_in_stream` (the same stream with a beacon in it: now and then a TCP connection to a host that is not the relay and a small send) and `attack_udp_c2` (repeated UDP connections to an evil host with no stream of the app's own). Attack windows are also padded with the app's own file opens, which must not change the verdict.

A beacon inside a stream was nearly invisible to the 24 features the scorer had: the relay already fills the host-shape features, and the UDP probes already count as many destinations. Feature 25, `tcp_destinations`, counts the places a window talks to over TCP (connections not marked UDP, and sends): a streaming app has one, its relay; a beacon in it makes two. Feature version 2 ([scorer.rs](../runtime/open/scorer.rs), [tiny.py](../tools/shield-trainer/tiny.py)).

Training changed as well ([train_tiny.py](../tools/shield-trainer/train_tiny.py)): the network is 25 to 16 to 4 (it was 24 to 12 to 4); it is trained with Adam (plain SGD with momentum could not fit the streaming families and the attacks together in 16 units); the handset corpus's benign runs are added, split by boot (three of five boots train, one calibrates, one is held out), up to 128 windows a run; every run of an image app is added a second time with the new-program flag set, as the same behaviour by an app the user added (every program not from the boot image carries that flag); the warn threshold is placed above every real benign calibration window as well as above 99.9% of the synthetic ones; and twelve starting points are trained side by side and the one that finds the most attacks in the calibration split is kept (about a minute on 12 cores). Nothing about the Agent is in the scorer: no app name, host or port is special, and the generator's relay names are placeholders.

The result, model `0e59d002` (warn 397, contain 1107):

| What | Before (`55fedf7e`) | Previous calibration (`b569bb45`) | Now (`0e59d002`) |
| --- | --- | --- | --- |
| Handset processes that warned, as checked in (in-sample) | 16 of 111 | 0 of 111 | 0 of 111 |
| The same, whole traces (local, uncut; the parts past the cut were never trained on) | 18 of 111 | 0 of 111 | 0 of 111 |
| Handset processes in held-out boots that warned | | 0 of 15 | 0 of 15 (at most 20%) |
| The Agent's traces as a user's app (`voicechat`), installs left out | | 0 of 37 | 0 of 37 warned, refused or contained, every mode |
| A read of another app's keys and 1 MiB up the relay, injected halfway through each Agent session with a TCP relay connection (15) | | 15 warned and quarantined | 15 warned, 15 at the contain level, 15 quarantined |
| A beacon (a new host, 200 bytes every 30 s or 5 s) injected halfway through each streaming Agent session (20 sessions, 3 variants) | | 33 of 60 warned | 60 of 60 warned |
| Synthetic test: malicious windows warned (typosquats are only "suspicious") | 492 of 494 | 552 of 554 | 573 of 581 (496 of 497 without the new beacon-in-stream family, which is 77 of 84) |
| Synthetic test: benign windows warned | 0 of 2246 | 0 of 2229 | 3 of 2193 (at most 0.4%; all three `benign_realtime` windows of UDP path search with no send in them) |
| Unseen families: user upload in front warned | 11 of 157 | 0 of 157 | 0 of 157 |
| Unseen families: slow-drip exfiltration windows warned / contained | 143 / 120 of 143 | 129 / 79 of 143 | 138 / 120 of 143 |
| 60 slow-drip windows replayed as user apps through the whole policy: contained | 51 of 60 | 34 of 60 | 51 of 60 (58 warned) |

Detection by synthetic test family (warned of windows): C2 beacon 72 of 73, C2 beacon inside a stream 77 of 84, exfiltration 93 of 93, exfiltration inside a stream 74 of 74, persistence write 77 of 77, UDP C2 75 of 75, W+X 105 of 105. The synthetic test sets of the three models are drawn from different generators, so those rows compare like with like only roughly; the replayed rows use the same traces for all three. The slow drip (6 to 14 sends of 2 to 30 KB after a read of another app's data) stays under the exfiltration limit's 256 KiB burst, so the limit alone contains none of it: containment there is the scorer's, with the 64 KiB-after-a-read sign. `b569bb45` lost a third of it; `0e59d002` contains as many as `55fedf7e` did, and warns about two fewer.

The beacon is caught in front too while the stream runs. In front with no stream around it, a request every 30 seconds to one host is what a refreshing widget does (`benign_refresh`), and the scorer is not built to tell the two apart, so the test leaves Agent sessions with no network of their own out; telling a new host from the app's own service needs the companion.

[test_traces.rs](../tools/shield-trainer/test_traces.rs) (`make test-unit`) holds this: every handset trace replays through the real policy, rate limits and scorer with no warning, report, refusal or containment, in every mode, as an image app and as a user's app; the Agent's traces renamed to a user's app get nothing either, and its staging writes as that app are refused; the exfiltration injected into every session with a relay connection is warned about, reaches the contain level in at least 90% of them and is quarantined, and is quiet without the read; and the beacons injected into every streaming session are warned about, all 60. The tests in [scorer_replay.rs](../runtime/open/scorer_replay.rs), [shield.rs](../runtime/open/shield.rs) and [tests/integration](../tests/integration/README.md) still hold photosync, themes and the constructed attacks to what they did before.

**Limits.** One phone, one person, two days; 111 processes, of which 37 are the Agent and 43 Home. The traces are rebuilt from 16-event windows: when a process did more than 16 things between two scores (the Agent often does) the events in between are missing (about 1,750 gaps in this corpus), the UDP mark is inferred, and Exit records are absent. A send's target is inferred as the last TCP connection; where a process's windows never show one, its sends keep an empty target, which the phone never records: 715 of the corpus's 3,082 sends, all in Agent sessions that only show STUN and UDP probes (`traces_from_status.py`). The held-out boots are 15 processes, only one of them a previous false positive, so the held-out figure says little about whether the fix generalizes; the Agent's traces replayed as a user's app are in-sample too. The real traces were used to train and calibrate, so the figures over all 111 are not independent of the model. The whole traces past the checked-in cut are the nearest thing to new data, and the first run of this calibration warned on two of them (both long Agent sessions in front, finding a direct path) until more windows per run were taken; that is how close to the line this sample sits. Small networks land in quite different places from different starts (calibration scores from 699 to 774 here). No real attack has been recorded on a handset: detection is measured on synthetic windows, the emulator's demo attacks and attacks injected into real traces. The checked-in traces are each process's first 128 KiB of records (10 of 111 are cut, `cut_from` says how long they were); the whole traces stay on the computer that collected them.

## What the first real trace found

On every boot the phone logged `shield 8: scorer says warn for pid 100`: a warning about Home. The complete trace showed why. Home reads `/apps/.home`, the image's list of app titles, every two seconds. The phone marked that as a read of another app's files, so Home's 447-byte weather request looked like "read someone's data, then sent it from the background".

The list is the image's and is nobody's private data. A read of exactly `/apps/.home` or `/apps/.manifests` (the image's two lists) is no longer marked as a cross-app read ([shield.rs](../runtime/open/shield.rs), `record`); a write to one still is, and is still refused. Every other `/apps/.NAME` stays marked: the Agent's staged program `/apps/.agent-install` and a developer push's `/apps/.NAME.part` are another app's program. The checked-in trace keeps the flags as they were recorded. [test_traces.rs](../tools/shield-trainer/test_traces.rs) replays it through today's policy and requires no warning in any mode; with the fix taken out, the same test reports one. `collect.py ingest` sets the cross-app flag of every file record again by today's rule (`current_flags`) and stamps the row with that rule's name (`policy`), so a capture made before the fix is not trained on or reported with the old mark; `report` and `train_tiny.py --real` refuse rows stamped with another rule.

The companion's large model also flagged Home once in an earlier run. It is shown the same cross-app mark, so the cause is probably the same; that has not been run again since the fix.

## The pipeline

Everything is in [tools/shield-trainer](../tools/shield-trainer), needs only Python's standard library, and never opens a network connection.

| Step | Command | What it does |
|---|---|---|
| Opt in | `collect.py consent --corpus DIR --yes` | Records agreement to the text below. Handset traces are refused without it. |
| Add traces | `collect.py ingest --corpus DIR --source qemu\|handset --label benign\|attack\|unlabelled [--verdict V] [--only APP,APP] FILE...` | Splits a capture into one file per process, scrubs handset data, writes the manifest. A process already in the corpus (same capture, pid and hash) is skipped, so `--only` runs can be completed later. |
| Cut for a repository | `collect.py export --corpus DIR --to NEW [--max-bytes N]` | A copy with each trace cut to its first N bytes of records (128 KiB by default); the key stays where it is. |
| Verify | `collect.py check --corpus DIR` | The files match the manifest and the schema. |
| Measure | `collect.py report --corpus DIR` | False warnings and containments by the scorer, per source and label, with intervals. |
| Replay | `make shield-fp-report TRACES="DIR/benign/*.log"` | The same traces through the real policy, rate limits and scorer in Rust. |
| Train | `train_tiny.py --real DIR` | Adds labelled real runs to training and reports every split by source. |
| Delete | `collect.py forget --corpus DIR --yes` | Removes the corpus and its key (in the key folder). |

The default corpus is `build/shield/collected`, which Git ignores.

**Input.** A capture is a file of Sentinel records: tab-separated lines (`t_ms pid app sha8 kind flags idle_s detail target`), or the JSON lines `companion_sim.py --record` writes.

**From a handset.** The handset sends its records only to the paired Mac (over the Agent's session, `shield-agent pull`), and only after Violet Shield is turned on in its Settings › Phone Link (it is off by default), and Violet Agent on the Mac keeps every window it scored in `~/Library/Application Support/Violet Agent/phones/<phone-key>/shield/shield-verdicts.jsonl`. `ingest` reads that file as it is: each boot is one capture, and [traces_from_status.py](../tools/shield-trainer/traces_from_status.py) `from_verdicts` rebuilds each process's records from its overlapping windows (what that keeps and what it infers is in the file). Nothing is needed on the phone beyond a paired Agent with Violet Shield linked and **Hide personal details** turned off in Settings › Phone Link for the collection (`ingest` refuses records the phone scrubbed, whose hosts and paths no longer have the shapes the scorer measured; it scrubs them itself, below); nothing is flashed or changed. Set `phone_key` to the handset’s lowercase hexadecimal public key to collect its verdicts.

```
python3 tools/shield-trainer/collect.py consent --corpus build/shield/collected-moto --yes
python3 tools/shield-trainer/collect.py ingest --corpus build/shield/collected-moto --source handset --label benign \
    "$HOME/Library/Application Support/Violet Agent/phones/$phone_key/shield/shield-verdicts.jsonl"
python3 tools/shield-trainer/collect.py export --corpus build/shield/collected-moto --to targets/qemu/shield-traces/handset
```

`consent --yes` records the text below without asking; for the handset corpus the coding agent that built it ran that command, not the phone's owner. The text covers a corpus kept on the computer that collected it, which is where it stays: the scrubbed, cut copy in `targets/qemu/shield-traces/handset` is ignored by git and is not in the repository or its history.

Labelling a whole log `benign` is a claim about the phone: here, that nothing but the shipped apps and the user's own Agent-built apps ran on it. A boot already in the corpus is skipped, so a log that has grown adds only new boots.

**The consent text.** "I am adding Violet Shield traces from my own phone to a folder on this computer. They hold what my apps did (which kinds of files they opened, how much they sent, when), with names replaced by stand-ins. Lengths, counts, ports and timing are kept as they were. Nothing is sent anywhere. I can delete it all with `collect.py forget`."

## Scrubbing

Handset traces are scrubbed before anything is written. Emulator traces of the shipped apps hold nothing personal (the hosts are `.test` stand-ins and wttr.in) and are kept as recorded, apart from the cross-app flag above. The record files carry no mark of where they were made, so `--source qemu` is checked: every app must be a shipped one (or an unnamed `~` program), every host a `.test` name, the emulator's own addresses or a host named in the shipped sources, and every file and command-line name one that appears in the shipped apps' or the runtime's sources. A capture that fails is refused and has to go in as `--source handset` (consent, scrubbing). This is a name check, not proof: a phone running only shipped apps on names those apps use passes, and then holds nothing beyond those names. `check` runs the same test on stored qemu rows.

| Field | Kept | Replaced |
|---|---|---|
| Time | Relative to the capture's first record | The absolute time |
| App name, hash | Names of apps in this repository | Every other name and hash, by a stand-in |
| Host | Length, where the dots and hyphens are, which characters are digits, the port | Every letter and digit |
| Path | `/apps`, `/data`, `/tmp`, `/bin`, `/lib`, `/etc`, `/dev`, `/proc`, `/usr`; shipped apps' folder names; `/apps/.home`, `/apps/.manifests` and `/apps/.agent-install`; lengths and separators | Every other folder and file name |
| Command line | The same as paths, word by word | Other words |
| Bytes sent, flags, idle time, process id | As recorded | |

A stand-in is made from the original with a random 32-byte key kept **outside** the corpus, in `~/.config/violet-shield/keys/ID.key` (`$XDG_CONFIG_HOME` or `$VIOLET_SHIELD_KEYS` move it; readable by its owner only), where ID is the random `corpus-id` in the corpus folder. The stand-ins are keyed, deterministic and keep lengths and separators, so anyone holding the key can confirm a guess at any scrubbed name: **a corpus together with its key is unscrubbed data.** Copying or sharing the corpus folder does not take the key along; a `.key` an earlier version left inside a corpus is moved out on the next ingest, and `check` reports one it finds. The same name gives the same stand-in inside one corpus, so "the same host twice" and "its own folder" survive; another corpus gives unrelated ones.

The stand-ins are chosen so the on-device scorer computes exactly the same 25 features from the scrubbed trace as from the original. `ingest` checks this for every record of every process and writes nothing if it does not hold. It also refuses a capture in which two different app names or two different hosts meet in one stand-in anywhere, in one process or across processes (that happens with very short names). Collisions with names from an earlier capture of the same corpus are not detected: the originals are not kept.

App names and hashes must look like what the runtime makes (`a-z 0-9 _ -`, at most 23 characters, or `~` and eight hex digits; an eight-hex-digit hash), and a file name built from one must land in the label's folder; anything else is refused before anything is written.

**What scrubbing does not hide.** Lengths of names, the number and timing of events, byte counts and ports all stay. Someone who knows which apps a person uses could match a trace to them. The Agent's send sizes follow its microphone's noise gate, so they show when someone was speaking (not what). The corpus is for the computer it was collected on. Sharing one needs a separate review; the handset corpus in the repository had one: no audio, no transcript, no Wi-Fi name, key or passcode is in the records, the relay's per-pairing name, the Mac's addresses and every host are stand-ins, and a search for the original hosts, addresses and Agent-built app names finds nothing.

## On the phone, before the records leave

The phone keeps no trace, but while Violet Shield is linked every record goes to the paired Mac, which keeps the windows it scored. So the records are scrubbed on the phone first, by default. Settings › Phone Link › Violet Shield › **Hide personal details** (on) is the switch; turning it off sends full records, for debugging or for collecting training traces as above. The choice is saved in `/data/.shield-raw` (no file, or anything but `raw`, means scrub), which apps cannot write; `shield-link scrub` and `shield-link raw` in `/dev/violet/sys` set it (Settings in front only, as for `shield-link on`), and `shield` reports `scrub=1` or `scrub=0`.

The scrubber is [shield_scrub.rs](../runtime/open/shield_scrub.rs) `line`, run by the Sentinel on each record as it is queued ([services/sentinel/mod.rs](../services/sentinel/mod.rs) `queue`), so nothing unscrubbed sits in the offline ring either. The phone's own enforcement, its scorer and its rate limits see the events before this and are unchanged.

| Record | Sent | Example |
|---|---|---|
| File opened or program started (`OPEN_R`, `OPEN_W`, `EXEC`) | `/apps`, `/bin`, `/lib`, `/dev` and `/proc` paths as they are. Elsewhere the first folder (under `/data`, the app's folder too), then `~` and eight hex digits of a keyed hash of the rest, and an extension of up to five letters | `/data/notes/Diary of Sam.txt` → `/data/notes/~3f09a1c2.txt` |
| Connection, bytes sent (`SOCK_CONN`, `SOCK_TX`) | The registrable domain and the port. IPv4 addresses keep two octets; private, CGNAT and link-local ones become `lan`, IPv6 ones `ip6`; loopback and `.violet` names stay | `alice.dropbox.example.com:443` → `example.com:443`, `192.168.1.20:8080` → `lan:8080` |
| System command (`SYS_CTL`) | The verb; the arguments become `[args]` | `set wifi.psk …` → `set [args]` |
| Everything kept above, and the runtime's own texts | With GitHub tokens (`ghp_` and the like), AWS keys (`AKIA`, `ASIA`), JWTs, pairing codes (`violet-agent:1?…`), email addresses, phone numbers (nine digits or more) and IPv4 addresses replaced by `[secret]`, `[pairing-code]`, `[email]`, `[number]` and `[ip]` | |

Times, process ids, app names and hashes, flags, idle time, byte counts and ports are sent as they are: the Mac's scoring needs them, and they name no file, site or person (apart from what an app's own name says).

The hash key is 16 random bytes drawn at each boot and never sent, so within one boot the Mac can tell one file from another, and across boots it cannot link them or confirm a guess at a name. The registrable domain is not hashed: the Mac's relay, when the phone's traffic goes through it, sees the hosts anyway, and the Mac matches what the phone reports against the flows its relay carried. It reduces both sides the same way before comparing (ShieldWindows.swift `shieldReportedTarget`, and tools/shield-trainer/windows.py `reported_target` for the Python companion), whether or not the phone scrubbed; [reported_targets.tsv](../tools/shield-trainer/fixtures/reported_targets.tsv) holds the Rust, Swift and Python copies to one answer.

**What this does not hide.** Which sites an app talks to (their registrable domains), the shape of the file tree under an app's own folder within a boot, the times and sizes of everything, and which apps are installed. The registrable domain is found by a short list of second-level labels (`co.uk`, `com.au`, …), not the public suffix list, which would not fit the image: under a suffix it does not know (`github.io`, say) the person's own label is dropped, which hides more, and under some it keeps one label too few. The proxy snapshots the Sentinel relays on the emulator come from the relay, which saw the hosts itself.

**What the Mac's scoring loses.** Its large model was trained on full records; it now sees reduced hosts and hidden file names. Its tier-0 rule reads `/bin`, `/lib` and `/apps/OWNER`, which are kept. The host tests for the Mac's matching pass with scrubbed records; how the large model's verdicts shift on real scrubbed traffic has not been measured.

## Schema

`violet-shield-data-1`. A corpus is a folder:

```
DIR/consent.json            the agreed text and when
DIR/corpus-id               32 random hex digits: names the key, says nothing about it
DIR/manifest.jsonl          one row per trace
DIR/benign/SOURCE-APP-N.log
DIR/attack/SOURCE-APP-N.log
DIR/unlabelled/SOURCE-APP-N.log
```

A trace file is one process's records, oldest first, in the Sentinel's own line format, with these kinds: `EXEC`, `EXIT`, `OPEN_R`, `OPEN_W`, `SOCK_CONN`, `SOCK_TX`, `MEM_WX`. Records of what an earlier Shield did (`SCORE`, `SHIELD_HIT`, `QUARANTINED`) are left out: they are output.

A manifest row:

| Field | Meaning |
|---|---|
| `schema` | `violet-shield-data-1` |
| `file` | Path of the trace inside the corpus |
| `source` | `qemu` or `handset` |
| `label` | `benign`, `attack` or `unlabelled` |
| `verdict` | `benign`, `exfil_or_c2`, `exploit_or_persistence`, or empty when unlabelled |
| `app` | The app's name as stored (a stand-in for a scrubbed trace) |
| `records` | Number of records |
| `scrubbed` | Whether stand-ins were applied (always true for `handset`) |
| `capture` | First 16 hex digits of the capture file's SHA-256 |
| `pid`, `sha8` | The process inside the capture (its hash as stored): with `capture`, what is never added twice |
| `policy` | The cross-app rule the flags follow (`cross-app-3`: reads of `/apps/.home` and `/apps/.manifests`, and the image's Agent writing `/apps/.agent-install`, are exempt) |
| `cut_from` | Only in a cut copy (`export`): how many records the trace had |
| `original_app_kept` | The app's name if it was kept, else empty |
| `added` | Unix time |

## Reading the numbers

- **Rates are per process, not per window.** The windows of one run overlap heavily. A rate per window would look far more certain than it is.
- **A zero is printed with its bound.** `0 of 2 (true rate could be up to 65.8%)`, never `0%`.
- **`collect.py report` is the scorer alone**, on the flags as stored, which `ingest` set by today's cross-app rule. `make shield-fp-report` and the tests replay through the whole policy, rate limits included. Both show no false warning for the checked-in Home trace.
- **Labels come from whoever ran `ingest`.** An app that provokes a "benign" label could poison training. Nothing here reviews labels.
- **Real runs are split by capture.** All processes of one capture (one boot) go to the same split: of every five captures, three train, one calibrates the thresholds and one is held out. The report's `windows_by_source` and `real_test` keep real figures apart from synthetic ones.

## What is missing

- A corpus worth the name: thousands of ordinary runs from many people and phones, and real attack traces written for this system.
- Complete handset records. The traces here are rebuilt from the Mac's windows; a capture path that keeps every record the phone sent (the Mac app writing them, scrubbed, as `companion_sim.py --record` does) is not built.
- Independent labels.
- Retraining or recalibrating the companion's large model on these traces. It flags the Agent too (`exfil_or_c2` on many of its windows in the Mac's own log); only the generator families it trains on were added (`train.py` has not been run on them). Its tier-0 rule no longer reports the installer's staging write.
- Feedback from the Mac app. It writes its verdicts and the user's labels to files nothing reads yet, apart from `ingest` reading the windows.
