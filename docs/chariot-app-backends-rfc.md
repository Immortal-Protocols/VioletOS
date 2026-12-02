# Free, metered Chariot app backends

Proposed for VioletOS and Chariot · December 2, 2026

Each shipped Violet phone entitles its owner to one free publishing **workspace**. The owner claims it through the Violet companion on first pairing. It contains one HTTPS function, one SQLite database and one private file store. Every app the owner publishes can use that workspace. For example, a shared scorekeeper and a photo journal can have different routes, records and permissions while using one allowance. An invited scorekeeper player consumes the scorekeeper owner's allowance. Invited app users can participate without claiming a phone entitlement.

Start with **Cloudflare Dynamic Workers, SQLite-backed Durable Objects and R2 Standard**. Chariot owns identity, the app URLs and publishing. Publishing writes a versioned JS bundle to R2. The shared gateway loads it into a publisher-specific isolate when a request arrives. Each owner can run different code and have a private database. A function can be published and callable for an entire idle month for the cost of storing its code. [Worker Loader][loader] · [Dynamic Worker pricing][dynamic-price] · [Durable Object limits][do-limits]

Today the Chariot gateway forwards an app request to a foreground server in an agent's GKE pod. A hibernating agent keeps its disk and the gateway returns 503. Under this proposal an incoming app request starts the function on demand. [Current agent-container hosting][chariot-host]

## Monthly cost to us

USD at public list prices checked December 2, 2026. Each publisher has a genuine custom function deployed for the entire month. In the ordinary workload **every publisher makes 1,000 requests**, stores 5 MB in SQLite and 50 MB of live files. The Dynamic Workers column models those same calls on three distinct days with one active release per day. This is a traffic scenario to measure in the pilot. Each column includes execution, the gateway, SQLite, files and recovery.

| Published owners | Original Workers for Platforms | Dynamic Workers, 3 active days | Regional AWS Lambda |
| ---: | ---: | ---: | ---: |
| 100 | $30/month | **$5/month** | $20/month |
| 10,000 | $237/month | **$95/month** | $87/month |
| 100,000 | $2,565/month | **$1,230/month** | $1,033/month |

**An idle fleet is cheap to publish.** Two 1 MB releases per owner total 200 GB at 100,000 owners. Storing all that code in R2 costs $3/month at list price, or $2.85 with the 10 GB allowance available. The Dynamic Worker activation charge for an uncalled release is $0. There is also a $5 shared Workers subscription. App records, files and publishing operations have their own meters. By comparison, the original design incurs $1,980/month for 99,000 deployed scripts above the 1,000 included. [R2 pricing][r2] · [Dynamic Worker pricing][dynamic-price] · [Workers for Platforms pricing][wfp-price]

At 100,000 publishers making the same 1,000 calls each, the total with Dynamic Workers is **$830 for one active day each, $1,230 for three, $2,630 for ten and $6,630 for thirty**. At $0.002 per active day, a single release reaches the original $0.02 marginal script fee in ten days. Lambda charges for invocations and billed runtime, so the $1,033 example also works for daily traffic if average duration and callback volume hold. At three days, AWS saves a further $197/month over Dynamic Workers at 100,000 publishers and about $8/month at 10,000. The expense of operating a second provider matters at those margins. [Dynamic Worker pricing][dynamic-price] · [Lambda pricing][lambda-price]

The **full-allowance monthly bill** assumes every owner makes 10,000 requests across all 30 days and uses the heavier data and CPU profile below.

| Published owners | Original Workers for Platforms | Dynamic Workers, 30 active days | Regional AWS Lambda |
| ---: | ---: | ---: | ---: |
| 100 | $31 | $10 | $27 |
| 10,000 | $943 | $1,407 | $1,644 |
| 100,000 | **$9,892** | $14,568 | $15,336 |

Pilot the on-demand Cloudflare path and record the days each release runs, requests and storage calls per owner. For heavily used functions, compare projected monthly bills and move the same bundle to Workers for Platforms where it pays. Switching at a billing boundary limits overlap between activation and script fees. Lambda is worth benchmarking for a fleet that uses its functions on many days but makes few callbacks. The phone keeps its Chariot URL across a change of runtime. [Worker isolation and dispatch][dispatch]

For ordinary use on the three-day Dynamic Workers scenario, set budgets of **$100, $200 and $1,600/month** at the three scales. The budgets add $50 plus 25% to modeled infrastructure, rounded up to the next $50, for incremental Chariot authentication, Postgres, deployment jobs, staging and billing variance. They assume spare capacity in the existing Chariot control plane. Staff, model inference and app generation, the existing fleet and relay, migration overlap, taxes and enterprise support are separate costs. Replace the estimates with a full billing period from the pilot.

## What the owner gets

| Resource | Proposed free allowance, shared across the owner's apps |
| --- | --- |
| Function | One published JS/TypeScript bundle, up to 1 MB compressed, with app-specific HTTP routes. 10,000 admitted requests per calendar month, up to 20 ms of tenant CPU and four bounded storage or outbound calls per request. Up to 30 publishes per month. |
| Database | One 25 MB SQLite database including indexes and bookkeeping. 100,000 application record reads and 10,000 record mutations per month. Named collections support keyed reads, indexed pagination and small atomic batches. |
| Files | 250 MB live, up to 10 MB per file. 1,000 puts and 5,000 gets per month across files. Upload and download requests count toward the function allowance. |

An owner can see usage per app and remaining capacity for the workspace. At 80% the owner sees a warning. At a monthly limit the affected operation returns `429` with the UTC reset time. At a storage limit a growing write is refused until space is freed. A separately rate-limited management path lets the owner export or delete data even when the app has exhausted its requests. Unpublishing the last app disables its route and removes any dedicated deployment. Closing the workspace revokes access and queues deletion of the database, files, recovery copies and releases. **The service stays free at the limit.**

## App URLs and record operations

Give each app an immutable, unique DNS label under `https://<app-id>.apps.chariots.sh`. Resolve that label in Chariot's trusted app registry to the workspace and app. Check the token audience against the resolved app before admitting a request. Two apps in one workspace have distinct URLs and share one function release and allowance.

The publisher administers app records through scoped get, put, delete and paginated list operations. App users call the function, which validates their input. Chariot owns a fixed records table keyed by app ID, collection and record ID inside the workspace database. The row includes the owner and a JSON payload. Violet Agent maintains payload validation and defaults in the generated handler. Platform tables hold grants, quota counters and file metadata. Start with indexed listing by collection and owner. Applications that need another index require a platform change.

The [gateway skeleton](../spikes/chariot-backend/gateway.mjs) exercises hostname routing, verified caller admission, quota refusal and dispatch to the selected release. Run `node --test spikes/chariot-backend/gateway.test.mjs` from the repository root. The test supplies in-memory adapters. The [workspace schema](../spikes/chariot-backend/workspace.sql) and [atomic request counter](../spikes/chariot-backend/admit.sql) sketch the database side of admission. Production authentication, atomic metering, release loading, SQLite/R2 access and credential provisioning are pilot implementation work.

## Phone enrollment and recovery

| Stage | Proposed behavior |
| --- | --- |
| Fulfillment | Provision a unique signing key in protected phone storage. Register its public key and a verifier for an independent high-entropy, reusable paper code against one entitlement. Pack the printed code with the phone. |
| Pair or recover | The companion makes its own key and asks Chariot for a fresh challenge bound to that key, the entitlement and the current link revision. The unlocked phone signs the challenge after pairing approval. Alternatively the owner enters the paper code over an authenticated connection to authorize the same exchange. The companion retains only its own key and publishing grant. |
| Activate the link | The first claim binds the entitlement to the signed-in publisher and reserves one workspace ID. Later links require that publisher’s sign-in plus either credential. In one transaction, check the expected revision, advance it and install the companion public key. Require the current link and proof of its key for publishing and renewal. Recheck it before a queued publish activates a release. |
| Retry and reuse | A retry of the same exchange can resume only while its link is current. Concurrent exchanges against one revision can have only one winner. A stale exchange requires fresh authorization. Either original credential can authorize another deliberate relink. Each relink preserves the workspace, app URLs, data and quota counters. |

### Generating and packing a matched pair

1. An authenticated fulfillment station reserves a random public entitlement ID for the physical shipment. On the flashed handset, a privileged provisioning service generates a fresh signing key using a vetted key-generation library and a cryptographically secure random source. It retains the private key and signs a fresh Chariot challenge bound to the entitlement ID and public key. The station relays only the public key and proof. Approve the key algorithm and persistence mechanism on each board before production. VioletOS documents that the Open Runtime currently seeds itself from timer jitter. Provisioning must fail closed until the signing service has a validated entropy source and protected key storage on that board. [Open Runtime entropy limitations](../runtime/open/README.md)
2. Independently, the station draws 16 random bytes from its OS CSPRNG (for example, Python `secrets.token_bytes(16)`). Encode all 128 bits as 26 unpadded Base32 characters. Print a grouped, typeable code and a QR containing the same versioned entitlement ID and code. The QR is data for the companion to scan. Keep the secret out of URLs, print history, logs and packing slips. [Python secrets](https://docs.python.org/3/library/secrets.html)
3. Over an authenticated fulfillment connection, Chariot verifies the phone proof and stores the public key plus an HMAC-SHA-256 verifier over the domain-separated, fixed-length entitlement ID and decoded paper secret, using a server-held key. At packing, scan the insert and ask the connected handset to sign a fresh challenge for the same ID. Activate the entitlement only after both checks pass. On an uncertain print or a spoiled insert, invalidate that paper verifier, issue a fresh code and repeat the match check. A normal re-pair never rotates either credential.
4. Before shipping either Moto model, test cold boot and supported OS updates for key persistence, deliberate relinking with each credential, and recovery after a destructive reset erases the phone key. Use the paper credential plus the bound account to authorize a replacement public key and revoke the lost one. Shipping cost estimates should include station integration, secure printing and replacement handling.

### How Chariot decides a phone key is genuine

For the pilot, Chariot trusts Violet fulfillment to enroll the correct handset. Shipment inventory creates one entitlement per authorized unit. Each packing station has its own enrollment-only credential issued by Violet, and Chariot limits that station to its assigned inventory. The customer pairing endpoint has no authority to enroll a key.

At the station, Chariot issues a short-lived enrollment challenge. The connected handset signs a versioned enrollment message containing the challenge, entitlement ID and its public key. The station submits that proof over its authenticated connection and vouches for the physical match. Chariot verifies the station's current authorization, inventory assignment, nonce and handset signature. In one transaction it consumes the challenge and binds the public key to the pending entitlement. An exact retry resumes the existing enrollment. A conflicting key for that unit is rejected. Log the station identity, entitlement ID and key fingerprint for audit, and support revoking a station credential.

At customer pairing, Chariot retrieves the enrolled public key from its registry and verifies a fresh pairing challenge with that key. A self-generated key submitted by a client cannot replace the registry entry. Paper recovery uses the enrolled verifier for that same entitlement. The factory process establishes provenance through the trusted station. It cannot independently establish that the private key was generated inside secure hardware. That stronger claim would require board-specific hardware attestation with a verified manufacturer trust chain.

Relinking changes companion publishing access. Account recovery and workspace ownership transfer are separate operations. Provide a way for the publisher to revoke and replace a compromised phone key or paper code. Track per-phone provisioning, printing, and replacement support separately from monthly cloud usage.

## Architecture

```mermaid
flowchart LR
    Ship["Fulfillment"] -->|provision reusable signing key| Phone["Violet phone"]
    Ship -->|pack separate recovery code| Paper["Sealed paper insert"]
    Phone -->|approve pairing and sign challenge| Companion["Violet companion"]
    Paper -.->|enter reusable recovery code| Companion
    Companion -->|authorize link or relink| Control["Chariot account API"]
    Control -->|replace active companion for workspace| Registry["Chariot Postgres"]
    Control -->|scoped publishing grant| Companion
    Companion -->|authorize publish| Builder["Violet Agent app builder"]
    Builder -->|build client| App["Phone app"]
    Builder -->|submit backend bundle| Control
    Control -. publishes bundle .-> Artifacts["Versioned code in R2"]
    App -->|HTTPS| Gateway["Chariot gateway on Cloudflare"]
    Artifacts -. load on demand .-> Function["Owner's isolated function"]
    Gateway -->|invoke| Function
    Function -->|scoped data calls| Gateway
    Gateway -->|admit and query| DB["Owner's SQLite database"]
    Gateway -->|stream| Files["Private R2 files"]
```

1. **Enroll and publish.** Require the claimed workspace's publishing grant at Chariot's account API. The app-only signup/publish path skips fleet namespace and pod provisioning and credit debits. Reuse Chariot's FastAPI service and Postgres for workspace ID, app IDs, deployment digest and status. The authenticated builder submits a handler and its API contract. The publisher tests the combined bundle, stores it immutably by workspace and digest, then conditionally switches the active digest in the owner's Durable Object. An idempotent deployment job reconciles its publication record with that pointer. Require the expected prior revision when publishing and retain the previous bundle for rollback. [Chariot architecture][chariot-arch]
2. **Invoke.** The phone calls its stable Chariot URL with a short-lived app token issued through sign-in or invite redemption. The gateway checks the route, audience, subject and scope. Admission in the owner's Durable Object checks quota and returns the active release digest. The gateway calls `LOADER.get(releaseKey, loadVerifiedBundle)` with a key derived from the workspace ID and digest. A cache miss reads the code from private R2 and verifies its digest. Set the 20 ms CPU and four-subrequest limits and provide only request-scoped methods for the authorized app and principal. Only the gateway can create storage capabilities. For a workspace placed on Workers for Platforms, the gateway invokes its dedicated script with equivalent limits. [Worker Loader][loader] · [Dynamic Worker limits][dynamic-limits] · [Dedicated Worker capabilities][dispatch-props] · [Dedicated Worker limits][custom-limits]
3. **Store records.** Use one platform-owned Durable Object class keyed by immutable workspace ID. Each instance has its own transactional SQLite database. The record key includes the app ID, collection and record ID. The trusted methods bind the caller to that app and enforce private-subject or workspace-shared access as declared. Sharing a collection between two apps requires an explicit owner grant. Fixed indexed queries, bounded page sizes and transactional quota counters keep reads and writes predictable. Accept an idempotency key on mutations so a phone retry after a dropped connection can recover the prior result. [SQLite storage API][do-sql]
4. **Store files.** The gateway streams bytes to and from shared private R2 buckets. It derives the object key from the authorized workspace, app, file ID and immutable version. For uploads, reserve bytes and a put in SQLite, enforce the reserved length while streaming, then commit the file pointer. An expiring reservation and a reconciliation job clean up interrupted uploads. File bytes never pass through the database actor. For downloads, verify access before each get and meter the operation. Keep a separately permissioned recovery copy and a nightly manifest of checksums and its matching SQLite recovery bookmark. Retain the latest complete snapshot until its successor verifies. [R2 Standard][r2] · [SQLite recovery][do-sql]

The **publisher** is the code trust boundary. An owner's apps share one program and release, so only owner-approved handlers belong in the bundle. Give each publisher its own isolate identity even when two bundles have the same contents. Bind each call's app and principal at invocation time, because other callers can reuse a warm isolate. The loader's outbound handler or the dedicated script's outbound Worker permits approved HTTPS destinations. Only trusted platform code holds storage bindings and enforces the operation budget. Rate-limit callers before dispatch, throttle new publishes during abnormal signup bursts, and let operations pause a noisy workspace independently. Rejected traffic that reaches a paid Worker can still cost money. [Dynamic Worker bindings][dynamic-bindings] · [Dynamic Worker egress][dynamic-egress] · [Outbound Workers][outbound]

## Cost model

All amounts below describe a 30-day month. MB and GB for application storage are decimal. Storage is the average billable footprint over the month. The model uses pooled allowances once per provider. R2 bills the average of daily peaks. Each workspace holds at most two 1 MB release artifacts. The three columns in each comparison price one fleet on one execution path. A mixed fleet needs both active subscriptions and actual usage allocated to each.

| Per published owner per month | Ordinary | Full allowance |
| --- | ---: | ---: |
| Admitted HTTP requests | 1,000 | 10,000 |
| Dedicated Worker CPU per request, including gateway overhead | 5 ms | 25 ms |
| Durable Object calls per HTTP request × active wall time per object call | 2 × 10 ms | 3 × 20 ms |
| Application records read / mutated | 5,000 / 200 | 100,000 / 10,000 |
| SQLite stored / live files stored | 5 MB / 50 MB | 25 MB / 250 MB |
| File puts / gets | 20 / 200 | 1,000 / 5,000 |

Translate product usage to cloud meters as follows. The factors for bookkeeping and indexes are engineering assumptions to measure in the pilot.

- **Dynamic Workers.** Use the $5 Workers Paid plan. Budget two Worker requests per app call (gateway and one function invocation) and 6 ms ordinary or 26 ms heavy CPU in aggregate, including a 1 ms average allowance for startup. Standard includes 10 million requests and 30 million CPU-ms, then charges $0.30/million requests and $0.02/million CPU-ms. Add $0.002 per distinct workspace/release/day beyond the first 1,000 across the entire account each month. A new version run on the same day adds another release-day. Budget one extra R2 Class B code read per call as a conservative cache-miss assumption. Measure actual loads, startup CPU and gateway-to-guest calls. At 100,000 ordinary owners active three days each the release-day charge is $598 and the additional R2 reads cost $36. [Dynamic Worker billing][dynamic-price] · [Standard Workers billing][workers-price] · [R2 pricing][r2]
- **Original dedicated functions.** Allow $25/month for Workers for Platforms and $5/month for the platform Workers Paid account. If the latter is already covered, subtract $5 from each baseline estimate. Workers for Platforms includes 1,000 scripts, 20 million inbound requests and 60 million CPU-ms each month. Additional units cost $0.02/script, $0.30/million requests and $0.02/million CPU-ms. The dispatch chain counts as one inbound request. [Platform pricing][wfp-price] · [Workers Paid][workers-price]
- **Database execution.** Multiply object calls by active seconds and 0.128 GB. The paid plan includes 1 million calls and 400,000 GB-s monthly. Overage costs $0.15/million calls and $12.50/million GB-s. Objects can become idle between calls. [Durable Objects pricing][do-price]
- **Database storage and operations.** Budget four platform row reads per HTTP request in addition to app reads. Budget two row writes per HTTP request, two per app mutation and two per file put for admission, indexes, quotas and file metadata. The first 25 billion row reads, 50 million row writes and 5 GB-month are included. Excess costs $0.001/million reads, $1/million writes and $0.20/GB-month. [SQLite billing][do-price]
- **Files and releases.** Model twice the live bytes for files and recovery, plus 2 MB of release artifacts per owner. Budget two Class A operations per put for the live and recovery copies, and one Class B operation per get plus one per put for verification. Add 60 operations of each class per owner-month for release and snapshot manifests. R2 Standard includes 10 GB-month, 1 million Class A and 10 million Class B operations. Excess costs $0.015/GB-month, $4.50/million A and $0.36/million B. R2 internet egress is $0. Round R2 and Durable Objects overages up to their billing units. [R2 pricing and rounding][r2] · [Durable Objects billing units][do-price]
- **Logs.** Disable collection of arbitrary tenant console output in production. Use aggregate counters and sample bounded, platform-generated diagnostics before ingestion. Budget 5 GB/month ingested and seven-day retention across the fleet. This fits the paid shared allowances of 50 GB ingested and 10 GB-month stored. [Observability pricing][logs-price]

| Original dedicated design, ordinary monthly bill | 100 | 10,000 | 100,000 |
| --- | ---: | ---: | ---: |
| Subscriptions and deployed scripts | $30.00 | $210.00 | $2,010.00 |
| Function requests and CPU | $0 | $0 | $32.80 |
| Database execution | $0 | $2.85 | $29.85 |
| Database rows and stored bytes | $0 | $9.00 | $293.00 |
| File operations, live storage, recovery and release artifacts | $0.02 | $15.15 | $199.83 |
| **Total** | **$30.02** | **$237.00** | **$2,565.48** |

At full allowance, 100,000 owners generate **1 billion HTTP requests and 4.2 billion billed SQLite row writes**. Writes alone cost $4,150 after the included 50 million. At that scale an additional **one durable row write per request adds $1,000/month**. This makes actual write amplification worth measuring from day one. The full-allowance figure is a workload scenario. Retries, hostile traffic, recovery jobs, storage churn or longer time spent active can raise the bill. Set a daily spend alert and compare the provider's meters with admitted traffic per workspace.

### How the Lambda alternative is priced

Use one on-demand ARM Lambda **Event Function** per publisher in US East (N. Virginia). A published function at zero traffic incurs $0 in Lambda requests and duration. The Cloudflare gateway calls the owner's function via a signed synchronous Invoke and passes a short-lived grant bound to that request, workspace, app and caller. Functions run in private subnets. Their common execution role has no app-data privileges. A shared private REST API exposes a fixed HTTPS integration to Chariot's trusted data gateway, which checks the grant and meters each database, file-metadata or approved outbound call. Put file bytes directly through the Cloudflare file route. This keeps the 10 MB file allowance independent of Lambda's synchronous payload limit. [Lambda pricing][lambda-price] · [Private APIs][aws-private-api] · [HTTP integrations][aws-integration] · [Lambda quotas][lambda-quotas]

| Monthly component at 100,000 ordinary publishers | Estimate | Assumption |
| --- | ---: | --- |
| Database, file operations, recovery and releases | $522.68 | Same usage as the Cloudflare paths |
| Cloudflare gateway | $67.40 | $5 plan, 200 million inbound calls including AWS callbacks, 3 CPU-ms total per original request |
| Lambda requests and runtime | $47.80 | 100 million invokes, 256 MiB, 100 ms average billed wall time including initialization and I/O |
| Private REST API | $350.00 | One callback per app request at $3.50/million |
| PrivateLink | $18.40 | Two availability zones × 720 hours × $0.01, plus 400 GB processed at $0.01/GB |
| AWS internet data out | $27.00 | 400 GB of chargeable-path responses before the shared 100 GB allowance, then $0.09/GB |
| **Total** | **$1,033.28** | **$1,532.20/month below the original $2,565.48** |

The Lambda row uses the pooled 1 million free requests and 400,000 free GB-s, then $0.20/million and $0.0000133334/GB-s. For all cohort sizes, allow 4 GB through PrivateLink per million callbacks. Allow 4 GB of AWS internet output per million ordinary app calls. The full-allowance case uses 250 ms billed duration, two callbacks, 5 ms aggregate trusted gateway CPU and 8 GB internet output per million app calls. The first 333 million REST calls cost $3.50/million, the next 667 million $2.80/million, then $2.38/million within this model. At 100,000 owners and full use the two billion callbacks alone cost $5,413.10. The calculation assumes the monthly AWS allowances are available, and excludes promotional credits. Keep production diagnostics in the sampled gateway stream. [Lambda rates][lambda-price] · [API Gateway and endpoint example][api-price] · [REST volume tiers][api-tiers] · [Data transfer][aws-transfer]

The regional alternative has two engineering costs to measure. First, database callbacks cross providers. Measure cold and warm billed duration, callbacks per request, end-to-end latency and bytes out. Second, Lambda's native timeout is wall time in whole seconds. Keep workloads requiring the advertised 20 ms tenant CPU boundary on Cloudflare until an independent execution meter enforces it on Lambda. Use the same two R2 artifacts for rollback and one active Lambda package per workspace. Before moving a large cohort, check actual uncompressed package sizes against the 300 GB regional managed-code limit, available concurrency and deployment API throughput. Self-managed S3 code storage is an option above that footprint and would add its own storage and operation charges. [Lambda timeout][lambda-timeout] · [Regional quotas and code storage][lambda-quotas]

## Build and migration

1. **Pilot with 100 publishers.** Add the function profile alongside the existing Chariot agent-container profile. The vendored RoseOS builder deploys a foreground process into an agent and records its release. The VioletOS Mac companion builds phone apps through its own workspace. Give the latter an authenticated publish operation and generate the app-scoped HTTPS client. The current Rust helper implements GET. Add bounded authenticated writes and streamed file transfer, with the existing `net` consent flow. Pilot fulfillment and first-pair enrollment on both boards. Exercise interrupted pairing, stale and concurrent exchanges, lost responses, and repeated relinks alternating between the same phone key and paper code. Verify that the old grant is revoked and the workspace data and quota counters survive recovery. Use a separate renewable, app-scoped device credential for runtime calls. Exercise a scorekeeper shared by two people and a second private app under the same owner, on both supported Moto models. [Current Chariot hosting][chariot-host] · [RoseOS builder](../companion/mac/roseos/prototypes/voice-phone-demo/rose/app_builder/app_host.py) · [VioletOS builder](../companion/mac/README.md) · [Phone HTTPS client](../apps/lib/violet/src/http.rs)
2. **Repurpose the existing app domain.** The planning assumption is that the Kubernetes app wildcard has no active users. Confirm against the app registry, ingress traffic and internal clients before changing DNS. Provision wildcard TLS on the new gateway and verify an end-to-end request against the new origin. Switch `*.apps.chariots.sh`, publish a test app through the builder, and verify its HTTPS route, authentication and storage. Keep the previous ingress and DNS target available for rollback until the cutover is verified. If an active app surfaces, preserve its hostname and migrate it separately. Keep the phone/Mac relay at `relay.chariots.sh`. [Current app hosting][chariot-host] · [Violet relay](../tools/chariot-relay/README.md)
3. **Expand to 10,000, then 100,000.** Before 10,000, reconcile a full billing period, restore a workspace from the matched file/SQL snapshot, and test revocation, cross-owner denial and two apps racing the last byte of quota. Restore application data with current access grants, deletion records and usage counters. Before 100,000, test a hot workspace and a fleet burst at 10× the full-allowance average (about 3,900 requests/s). Queue any placements on Workers for Platforms with backoff under its 1,200 management calls per five minutes. Use host integration tests for the client and quota behavior, then check device consent and transfers on both phones. [Provider management limits][wfp-limits] · [Host integration tests](../tests/integration/README.md)

For staffing, allow **6–10 engineer-weeks** for the single-provider pilot, including publishing and account integration, storage and metering, and a real device migration/restore drill. At an illustrative loaded rate of $4,000 per engineer-week, that is **$24,000–$40,000 once**. A second runtime and its operating costs need a separate estimate. Porting the existing fleet depends on the inventory. For a before-and-after infrastructure comparison, use Chariot's allocated GKE and disk spend and observed active days. The published $0.20 per active small-agent day is Chariot's customer tariff. [Chariot image pricing][chariot-images]

[chariot-arch]: https://github.com/Immortal-Protocols/ProtocolsBackend/blob/601466318fa93914d8e569670a1a00e252cf4a5c/chariot/docs/architecture.md
[chariot-host]: https://github.com/Immortal-Protocols/ProtocolsBackend/blob/601466318fa93914d8e569670a1a00e252cf4a5c/chariot/docs/agent-app-hosting.md
[chariot-images]: https://github.com/Immortal-Protocols/ProtocolsBackend/blob/601466318fa93914d8e569670a1a00e252cf4a5c/chariot/docs/builtin-images.md
[dispatch]: https://developers.cloudflare.com/cloudflare-for-platforms/workers-for-platforms/how-workers-for-platforms-works/
[dispatch-props]: https://developers.cloudflare.com/cloudflare-for-platforms/workers-for-platforms/configuration/dynamic-dispatch/
[custom-limits]: https://developers.cloudflare.com/cloudflare-for-platforms/workers-for-platforms/configuration/custom-limits/
[outbound]: https://developers.cloudflare.com/cloudflare-for-platforms/workers-for-platforms/configuration/outbound-workers/
[wfp-limits]: https://developers.cloudflare.com/cloudflare-for-platforms/workers-for-platforms/reference/limits/
[wfp-price]: https://developers.cloudflare.com/cloudflare-for-platforms/workers-for-platforms/reference/pricing/
[workers-price]: https://developers.cloudflare.com/workers/platform/pricing/
[do-limits]: https://developers.cloudflare.com/durable-objects/platform/limits/
[do-sql]: https://developers.cloudflare.com/durable-objects/api/sqlite-storage-api/
[do-price]: https://developers.cloudflare.com/durable-objects/platform/pricing/
[r2]: https://developers.cloudflare.com/r2/pricing/
[logs-price]: https://developers.cloudflare.com/observability/pricing/
[loader]: https://developers.cloudflare.com/dynamic-workers/api-reference/
[dynamic-price]: https://developers.cloudflare.com/dynamic-workers/pricing/
[dynamic-limits]: https://developers.cloudflare.com/dynamic-workers/usage/limits/
[dynamic-bindings]: https://developers.cloudflare.com/dynamic-workers/usage/bindings/
[dynamic-egress]: https://developers.cloudflare.com/dynamic-workers/usage/egress-control/
[lambda-price]: https://aws.amazon.com/lambda/pricing/
[lambda-quotas]: https://docs.aws.amazon.com/lambda/latest/dg/gettingstarted-limits.html
[lambda-timeout]: https://docs.aws.amazon.com/lambda/latest/dg/configuration-timeout.html
[aws-private-api]: https://docs.aws.amazon.com/apigateway/latest/developerguide/apigateway-private-apis.html
[aws-integration]: https://docs.aws.amazon.com/apigateway/latest/developerguide/setup-http-integrations.html
[api-price]: https://aws.amazon.com/api-gateway/pricing/
[api-tiers]: https://docs.aws.amazon.com/whitepapers/latest/best-practices-api-gateway-private-apis-integration/cost-optimization.html
[aws-transfer]: https://aws.amazon.com/ec2/pricing/on-demand/
