# Free, metered Chariot app backends

Proposed for VioletOS and Chariot · December 2, 2026

Each shipped Violet phone entitles its owner to one free publishing **workspace**. The owner claims it through the Violet companion on first pairing. It contains one HTTPS function, one SQLite database and one private file store. Every app the owner publishes can use that workspace. For example, a shared scorekeeper and a photo journal can have different routes, records and permissions while using one allowance. An invited scorekeeper player consumes the scorekeeper owner's allowance. Invited app users can participate without claiming a phone entitlement.

Start with **Cloudflare Dynamic Workers, SQLite-backed Durable Objects and R2 Standard**. Existing Chariot accounts handle publisher sign-in and recovery. Cloudflare owns workspace state, app-user authorization, app URLs and publishing. Publishing writes a versioned JS bundle to R2. The shared gateway loads it into a publisher-specific isolate when a request arrives. Each owner can run different code and have a private database. A function can be published and callable for an entire idle month for the cost of storing its code. [Worker Loader][loader] · [Dynamic Worker pricing][dynamic-price] · [Durable Object limits][do-limits]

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

For ordinary use on the three-day Dynamic Workers scenario, set budgets of **$100, $200 and $1,600/month** at the three scales. The budgets add $50 plus 25% to modeled infrastructure, rounded up to the next $50, for edge authentication, registry reads, publishing jobs, staging and billing variance. These are provisional budgets. Price the chosen zone-level rate-limiting plan and measure KV, identity and control-plane usage before rollout. Staff, model inference and app generation, the existing fleet and relay, migration overlap, taxes and enterprise support are separate costs. Replace the estimates with a full billing period from the pilot.

## What the owner gets

| Resource | Proposed free allowance, shared across the owner's apps |
| --- | --- |
| Function | One published JS/TypeScript bundle, up to 1 MB compressed, with app-specific HTTP routes. 10,000 admitted requests per calendar month, up to 20 ms of tenant CPU and four bounded storage or outbound calls per request. Up to 30 publishes per month. |
| Database | 25 MB of logical record storage, including keys and index charges. 100,000 application record reads and 10,000 record mutations per month. Named collections support keyed reads, indexed pagination and small atomic batches. |
| Files | 250 MB live, up to 10 MB per file. 1,000 puts and 5,000 gets per month across files. Upload and download requests count toward the function allowance. |

An owner can see usage per app and remaining capacity for the workspace. At 80% the owner sees a warning. At a monthly limit the affected operation returns `429` with the UTC reset time. At a storage limit a growing write is refused until space is freed. A separately rate-limited management path lets the owner export or delete data even when the app has exhausted its requests. Unpublishing the last app disables its route and removes any dedicated deployment. Closing the workspace revokes access and queues deletion of the database, files, recovery copies and releases. **The service stays free at the limit.**

### Admission and recovery policy

Each workspace gets 9,500 monthly requests usable by any authorized subject and 500 more usable only by the publisher. Across apps, use a token bucket per verified workspace and subject (pilot default: burst 30, refill 1/second). Apply it before monthly admission. Rate-limit responses carry the relevant retry time. The owner can set an optional lower guest allowance per app. Enforce that allowance in the actor before consuming workspace capacity.

The actor durably reserves 25 slots at a time and consumes them in memory without yielding. It chooses the shared pool first, determines owner status from its trusted membership, and resets cached slots at the UTC month boundary. On eviction, unspent slots in an outstanding block are forfeited. Repeated evictions can reduce usable capacity; measure forfeiture in the pilot and reduce the block size for sparse traffic if needed. Expose reserved and consumed estimates separately. During PITR recovery, fence traffic, preserve current enforcement counters and grants outside the object being restored, then reconcile them before reopening it.

Charge logical bytes transactionally on insert, replacement and delete, including serialized keys, payloads and a documented per-index charge. A delete immediately refunds those bytes. For the pilot use a separate 40 MB physical ceiling for the 25 MB logical allowance. Monitor allocated bytes and reusable free pages, allow page reuse at the ceiling, and roll back a growth transaction if its resulting footprint crosses the ceiling. Preserve space for deletes and admin operations. Test delete-then-reinsert at both limits, and measure fragmentation and cost before promising the physical budget.

## App URLs and record operations

Give each app an immutable, unique DNS label under `https://<app-id>.apps.chariots.sh`. Resolve that label in Chariot's trusted app registry to the workspace and app. Check the token audience against the resolved app before admitting a request. Two apps in one workspace have distinct URLs and share one function release and allowance.

The publisher administers app records through scoped get, put, delete and paginated list operations. App users call the function, which validates their input. Chariot owns a fixed records table keyed by app ID, collection and record ID inside the workspace database. The row includes the owner and a JSON payload. Violet Agent maintains payload validation and defaults in the generated handler. Platform tables hold grants, quota counters and file metadata. Start with indexed listing by collection and owner. Applications that need another index require a platform change.

The [gateway skeleton](../spikes/chariot-backend/gateway.mjs) exercises hostname routing, verified caller admission, quota refusal and dispatch to the selected release. Run `node --test spikes/chariot-backend/*.test.mjs` from the repository root with Node 22.13 or later. The tests exercise gateway adapters and the actual quota SQL against in-memory SQLite. The [workspace schema](../spikes/chariot-backend/workspace.sql) and [atomic request counter](../spikes/chariot-backend/admit.sql) sketch the database side of admission. Production authentication, atomic metering, release loading, SQLite/R2 access and credential provisioning are pilot implementation work.

## Phone enrollment and recovery

**One phone, two reusable codes, one active companion.** Chariot issues both codes, so it can recognize either one when the owner pairs a Mac.

1. **Pack the phone.** An authorized station calls the fulfillment-only `POST /fulfillment/entitlements` once per shipment item. Chariot generates two independent 128-bit random secrets and stores their keyed hashes against that entitlement. The station writes one code to protected phone storage and prints the other as a QR and typeable text inside the box. Match both to the shipment before sealing it. A packing retry uses the same entitlement. Keep plaintext codes out of logs.
2. **Link a Mac.** The owner signs in with their existing Chariot account. On approved, encrypted pairing, the phone passes its code to the companion. The owner can enter the paper code instead. The companion submits the code and a signed publisher token to `POST /companion/link` over HTTPS, discards its copy and saves the returned publishing token in its keychain. First use binds the workspace to the owner's account.
3. **Switch Macs.** With the bound account and either code, replace the active publishing token in one transaction. Check that token at publish, renewal and queued release activation. Bind retries to the original link revision so a delayed retry cannot reclaim access. Apps, data and quota stay with the workspace.

Both codes remain valid after linking. A copied code can be presented like the original, so relinking also requires the bound account. Allow the publisher to revoke and replace an exposed code. The paper code remains usable if a reset erases the phone copy.

## Architecture

```mermaid
flowchart TB
    Mac["Violet companion and Agent app builder"]
    Accounts["Existing Chariot accounts<br/>Publisher sign-in and recovery"]
    Mac -->|Sign in| Accounts
    Accounts -->|Signed publisher token| Mac
    subgraph Edge["Cloudflare app backend"]
        Control["Publishing API"]
        Registry["Workspace registry<br/>Ownership, routes and active companion"]
        Code["Private R2 release code"]
        Gateway["App gateway<br/>Authorize caller and check quota"]
        Fn["Publisher's function"]
        Data["Publisher's SQLite and private R2 files"]
        Control --> Registry
        Control --> Code
        Gateway -->|Resolve app| Registry
        Gateway -->|Invoke| Fn
        Code -.->|Load release| Fn
        Fn -->|Scoped data calls| Gateway
        Gateway --> Data
    end
    Mac -->|Link or publish| Control
    App["Phone app"] -->|app-id.apps.chariots.sh| Gateway
```

1. **Enroll and publish.** Existing Chariot account management signs in the publisher, handles account recovery and issues a short-lived signed token for the publishing API. The Cloudflare control Worker verifies the issuer, audience, expiry and signature against cached Chariot public keys. Bind entitlements to the stable issuer and subject. Linking requires either fulfillment code. Publishing also requires the active companion grant. The edge registry owns workspace membership and app routes. The edge app-user service handles sign-in and invite redemption and issues separate app-scoped tokens.

   **Pilot outage check.** Take the Chariot account API and its Postgres offline. Fresh publisher sign-in should wait. Redeem an app invite, invoke a previously published app, and read and write a record through the gateway. These operations must succeed using edge state alone.

   The companion uploads only the changed app's compiled handler and API contract. Store immutable modules by digest in private R2. A server-side publisher takes the current workspace manifest, changes or removes one app entry, generates the router and validates the combined 1 MB release. Check the companion link and compare the prior manifest revision in the workspace actor before activation. On conflict, rebuild from the latest manifest and reject conflicting edits to the same app. Keep the previous manifest for rollback. Garbage-collect modules only after active, rollback and pending releases release their references. A new Mac can update or unpublish one app without possessing sibling source.
2. **Invoke.** Apply zone WAF and per-source rate limits on the proxied wildcard before invoking the Worker. Disable alternate public Worker ingress. Resolve the hostname using edge-cached KV mappings from the registry. Never reassign a retired label. Verify the JWT signature, algorithm, issuer, expiry, app audience and scope using edge-cached JWKS with bounded refresh on an unknown key. Fail closed if verification fails. In the same workspace actor call used for admission, check active app membership, subject authorization and revocation epoch against current state. A stale route or revoked token cannot authorize dispatch. Apply the caller and monthly limits below and return the active release digest. The gateway calls `LOADER.get(releaseKey, loadVerifiedBundle)` with a key derived from the workspace ID and digest. A cache miss reads the code from private R2 and verifies its digest. Set the 20 ms CPU and four-subrequest limits and provide only request-scoped methods for the authorized app and principal. Only the gateway can create storage capabilities. For a workspace placed on Workers for Platforms, the gateway invokes its dedicated script with equivalent limits. [Worker Loader][loader] · [Dynamic Worker limits][dynamic-limits] · [Dedicated Worker capabilities][dispatch-props] · [Dedicated Worker limits][custom-limits]
3. **Store records.** Use one platform-owned Durable Object class keyed by immutable workspace ID. Each instance has its own transactional SQLite database. The record key includes the app ID, collection and record ID. The trusted methods bind the caller to that app and enforce private-subject or workspace-shared access as declared. Sharing a collection between two apps requires an explicit owner grant. Fixed indexed queries, bounded page sizes and transactional quota counters keep reads and writes predictable. Accept an idempotency key on mutations so a phone retry after a dropped connection can recover the prior result. [SQLite storage API][do-sql]
4. **Store files.** The gateway streams bytes to and from shared private R2 buckets. It derives the object key from the authorized workspace, app, file ID and immutable version. For uploads, reserve bytes and a put in SQLite, enforce the reserved length while streaming, then commit the file pointer. An expiring reservation and a reconciliation job clean up interrupted uploads. File bytes never pass through the database actor. For downloads, verify access before each get and meter the operation. Keep a separately permissioned R2 recovery copy. On the first application-data change since a verified snapshot, durably mark the workspace dirty and schedule its snapshot alarm in the same transaction. Coalesce changes into one nightly run. Record the data revision, file checksums and matching SQLite bookmark; clear dirty only if verification succeeds and that revision is still current. Retry failures and reschedule intervening changes. An unchanged workspace schedules no nightly work. SQLite recovery relies on Cloudflare’s 30-day PITR window. If an idle workspace’s old bookmark expires, select a timestamp inside the window over which its application data was unchanged and verify against the manifest. If no matching point is available, report the restore as unavailable. The R2 copies remain on Cloudflare. Off-provider recovery and periodic SQL exports are outside this estimate. [R2 Standard][r2] · [SQLite recovery][do-sql]

The **publisher** is the code trust boundary. An owner's apps share one program and release, so only owner-approved handlers belong in the bundle. Give each publisher its own isolate identity even when two bundles have the same contents. Bind each call's app and principal at invocation time, because other callers can reuse a warm isolate. The loader's outbound handler or the dedicated script's outbound Worker permits approved HTTPS destinations. Only trusted platform code holds storage bindings and enforces the operation budget. Rate-limit callers before dispatch, throttle new publishes during abnormal signup bursts, and let operations pause a noisy workspace independently. Rejected traffic that reaches a paid Worker can still cost money. [Dynamic Worker bindings][dynamic-bindings] · [Dynamic Worker egress][dynamic-egress] · [Outbound Workers][outbound]

## Cost model

All amounts below describe a 30-day month. MB and GB for application storage are decimal. Storage is the average billable footprint over the month. The model uses pooled allowances once per provider. R2 bills the average of daily peaks. The baseline allows 2 MB for the active and rollback release. Measure any additional staged or separately retained module bytes. The three columns in each comparison price one fleet on one execution path. A mixed fleet needs both active subscriptions and actual usage allocated to each.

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
- **Files and releases.** Model twice the live bytes for files and recovery, plus 2 MB of release artifacts per owner. Budget two Class A operations per put for the live and recovery copies, and one Class B operation per get plus one per put for verification. Add a conservative ceiling of 60 operations of each class per owner-month in the modeled workload for release and snapshot manifests. R2 Standard includes 10 GB-month, 1 million Class A and 10 million Class B operations. Excess costs $0.015/GB-month, $4.50/million A and $0.36/million B. R2 internet egress is $0. Round R2 and Durable Objects overages up to their billing units. [R2 pricing and rounding][r2] · [Durable Objects billing units][do-price]
- **Logs.** Disable collection of arbitrary tenant console output in production. Use aggregate counters and sample bounded, platform-generated diagnostics before ingestion. Budget 5 GB/month ingested and seven-day retention across the fleet. This fits the paid shared allowances of 50 GB ingested and 10 GB-month stored. [Observability pricing][logs-price]

| Original dedicated design, ordinary monthly bill | 100 | 10,000 | 100,000 |
| --- | ---: | ---: | ---: |
| Subscriptions and deployed scripts | $30.00 | $210.00 | $2,010.00 |
| Function requests and CPU | $0 | $0 | $32.80 |
| Database execution | $0 | $2.85 | $29.85 |
| Database rows and stored bytes | $0 | $9.00 | $293.00 |
| File operations, live storage, recovery and release artifacts | $0.02 | $15.15 | $199.83 |
| **Total** | **$30.02** | **$237.00** | **$2,565.48** |

The tables retain the original write-through baseline for comparison. At 100,000 full-allowance publishers, replacing one admission write per request with one per 25 saves up to 960 million writes, about $960/month at the modeled overage rate. The second bookkeeping write is still budgeted. KV, rate-limiting, physical storage overhead and dirty-snapshot savings need pilot measurements.

Under that baseline, 100,000 owners generate **1 billion HTTP requests and 4.2 billion billed SQLite row writes**. Writes alone cost $4,150 after the included 50 million. At that scale an additional **one durable row write per request adds $1,000/month**. This makes actual write amplification worth measuring from day one. The full-allowance figure is a workload scenario. Retries, hostile traffic, recovery jobs, storage churn or longer time spent active can raise the bill. Set a daily spend alert and compare the provider's meters with admitted traffic per workspace.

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

## Implementation ownership

The private `Immortal-Protocols/ProtocolsBackend` repository owns the production Chariot services and their deployment configuration under `chariot/`. VioletOS owns the handset and companion clients. Repository ownership and deployment location are separate decisions.

| Component | Source repository | Runs where and owns what |
| --- | --- | --- |
| Publisher accounts | Private Chariot | Existing account service and Postgres. Sign-in, account recovery and scoped publisher token issuance. |
| Fulfillment | Private Chariot | Shipment-authorized issuance endpoint on the edge and a client on the packing station. Generate the two codes, write the handset code through the Violet provisioning interface and print the paper code. |
| Publishing control plane | Private Chariot | Cloudflare Workers, registry Durable Objects and R2. Bind entitlements, replace companion grants, assemble app modules, and activate workspace releases. |
| App runtime and operations | Private Chariot | Cloudflare gateway, edge app-user identity, Dynamic Workers, Durable Objects with SQLite, and R2. Own hostname routing, quotas, records, files, recovery, DNS, WAF and deployment configuration. |
| Handset credential and pairing | VioletOS | A privileged handset component accepts the factory-provisioned reusable code, persists it in protected device storage and releases it to the companion on approved encrypted pairing. Verify storage and update behavior on both Moto boards. |
| Violet Agent companion and app builder | VioletOS | The Mac companion handles Chariot sign-in, receives the phone code or scans the paper code, exchanges it and stores the publishing grant in macOS Keychain. The builder submits each app’s handler and puts the returned stable URL in the generated client. |

Private Chariot owns the versioned API contract for publisher tokens, linking, publishing and app URLs. VioletOS owns the phone provisioning and pairing protocol. Test the boundary with fixtures in both repositories. The gateway and SQL examples in this RFC PR are reviewable prototypes. Implement and deploy their production counterparts from private Chariot.

## Build and migration

1. **Pilot with 100 publishers.** Add the function profile alongside the existing Chariot agent-container profile. The vendored RoseOS builder deploys a foreground process into an agent and records its release. The VioletOS Mac companion builds phone apps through its own workspace. Give the latter an authenticated publish operation and generate the app-scoped HTTPS client. The current Rust helper implements GET. Add bounded authenticated writes and streamed file transfer, with the existing `net` consent flow. Pilot fulfillment and first-pair enrollment on both boards. Exercise interrupted pairing, stale and concurrent exchanges, lost responses, and repeated relinks alternating between the same phone code and paper code. Verify that the old grant is revoked and the workspace data and quota counters survive recovery. Use a separate renewable, app-scoped device credential for runtime calls. Exercise a scorekeeper shared by two people and a second private app under the same owner, on both supported Moto models. [Current Chariot hosting][chariot-host] · [RoseOS builder](../companion/mac/roseos/prototypes/voice-phone-demo/rose/app_builder/app_host.py) · [VioletOS builder](../companion/mac/README.md) · [Phone HTTPS client](../apps/lib/violet/src/http.rs)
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
