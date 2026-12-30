# Local record socketpairs for native process spawning

The standalone trial enables record pairs with `VIOLET_CHATGPT_TRIAL=1`.
Standard images continue to return EOPNOTSUPP for this socket type.
Host tests exercise the trial implementation.

Cargo configures a jobserver hook before spawning compilation commands. With the
shipped Rust standard library, an otherwise empty `Command::pre_exec` hook uses
an AF_UNIX SOCK_SEQPACKET pair for the fork/exec error channel. Violet previously
accepted only SOCK_STREAM pairs: ordinary compiler probes worked, but Cargo's
compilation spawn returned EOPNOTSUPP before executing rustc.

`runtime/open/seqpacket.rs` implements a separate byte-record endpoint. It does
not treat a stream as a record transport. Both endpoint kinds reserve the same
`loopback::Budget` lease, with unchanged foreground, per-owner, global and floor
quotas. A record direction holds at most the existing 32 KiB pipe byte cap and 64
records, including empty records. Oversized sends fail EMSGSIZE; full queues
return EAGAIN without queuing a prefix. Allocation failures leave the queue
unchanged. Dropping the last description closes its endpoint, discards unread
incoming records, and releases the budget after both endpoints are gone.

One read/recv consumes one record and discards its unreturned tail. MSG_PEEK
keeps it; MSG_TRUNC returns the original length. recvmsg reports truncation and
MSG_EOR, so an empty record differs from EOF. Empty records are readable even
though FIONREAD is zero. read/readv with zero total capacity remain no-ops;
recv/recvmsg may consume a record with zero capacity. Vectored reads and writes
are one record operation, including after a blocking retry. Failed user-buffer
copies do not consume the record. New message/vector waits retain a weak carrier
identity and reject a closed/reused descriptor instead of redirecting the call.

CLOEXEC and nonblocking flags use the ordinary descriptor mechanisms. Both ends
share the existing wait-key notification path; readiness covers record/data
capacity, EOF, shutdown and peer close. Socket type/domain/name queries report
an unnamed AF_UNIX record pair. This is socketpair support, not pathname bind or
listen support. Unknown record-socket flags/options fail explicitly. Ancillary
sends on a record pair return EOPNOTSUPP before queuing anything. The existing
stream SCM_RIGHTS path is unchanged; no descriptor-rights queue is borrowed for
records.

There is no capability, Shield, process execution or mutable-code policy change.
In particular this does not authorize executing Cargo build scripts or loading
procedural macros from a mutable project directory. It fixes a standard local
process API needed even for a pure offline Rust dependency.

Verification lives in the existing host integration suite:

```
tests/integration/run.sh 'scenarios::net::'
make test-unit
```

The pure record/transfer code is shipped unchanged into those host tests, with
only app memory faked at its narrow boundary. It covers boundaries, truncation,
peek, empty records/pressure, byte pressure, shared quotas, descriptor lifetime,
half-close, EOF/HUP/poll, vectored atomicity and failed-copy recovery. The manual
native fixtures in `runtime/open/tests/seqpacket_probe.rs`
and `seqpacket_spawn_probe.rs` exercise the actual kernel/dispatch, including flags,
blocking retries, CLOEXEC, dup/last-close and descriptor reuse. A private emulator
Cargo fixture proves ordinary offline local-dependency compilation and a normal
installed app launch; it adds no QEMU suite, make target or CI job.
