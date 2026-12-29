Paired app delivery candidate for the December 28 release test.

The tested base is 6b3deaa98a5aea5beaf56d8c754c33ead5e97100. The recorded 28 installation attempts include retries: 17 succeeded, eight timed out, two were replaced by another install and one hit the installed-app limit. These counts do not measure the success rate of unique app requests.

The Mac previously allowed a separate active send for each package. The phone has one app staging transfer and aborts it when another begins. App and prerequisite sends now use the existing single-slot job queue. Each queued item rechecks the phone, mission and active builder before starting, so switching phones or stopping a waiting build prevents that send.

Bundle flow control previously announced each durable offset once. Losing the initial ready or a burst-tail acknowledgement could leave both peers waiting until the phone's existing 60-second idle deadline. The phone now reannounces its durable offset every two idle seconds through the existing control send on both paths. Retrying progress never writes bytes, extends expiry or claims an installation. The Mac can also repeat the matching finish command after an explicit retry of the final durable offset. Request, package and phone checks still apply.

The recorded timeout logs do not contain progress offsets, so they do not establish which packet was lost in every incident. The candidate adds bounded recovery logging for the next paired test. A lost begin packet or a broken data path remains a separate possible failure. The installed-app cap and stale Try again labels are unchanged.

Validation completed locally:

- All 245 active Agent host tests passed; one existing test is ignored. The 17 bundle tests include durable-progress recovery, unchanged expiry, exact request identity, corruption, cancellation and disconnect.
- AppBundleDeliveryHost passed with the candidate. Compiling the same new fixture against the old transport failed at “lost finish not recovered”.
- ProjectQueueHost passed its simultaneous-ready-app and disconnect cases using the production HostJobQueue.
- The full Mac source typecheck passed. Its output is recorded locally in build/qa/mac-typecheck.log.

Paired acceptance still required:

1. Use the matching Mac and phone candidate together. Start two independent builds close together and confirm both install automatically without either replacing the other.
2. Run a small Python app and a multi-megabyte native game through the same path. Verify exact installed bytes and saved progress.
3. Exercise a relay/direct handoff during transfer and record the recovered durable offset, installation receipt and elapsed time.
4. Interrupt or cancel a queued build, disconnect and reconnect, and verify canceled work stays canceled and no transfer changes destination.

No physical phones, live app profiles, boot slots or product credentials were used by this investigation. The candidate is local and has not been pushed or merged.
