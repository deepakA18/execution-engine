# Rust order execution engine

**Draft** 
Deepak A.
Created 15 December 2026

## 1. Long-term goal and first prototype

The long-term goal is to build a high-performance Rust execution engine that keeps order submission, cancellation and fill processing fast and predictable under sustained load and during bursts. Every optimization must preserve correct order state, including when events arrive late, repeat or conflict.

Two questions guide performance work. At a fixed input rate, how low can we bring p99 latency? At a fixed latency budget, how many events per second can we sustain without a growing backlog? The first benchmarks will establish a baseline for choosing numerical targets.

### First prototype

Build a tested, benchmarked simulation in roughly 14 days. Track an order from creation through submission, fills, rejection or cancellation. Start with **one thread, one account, one instrument and one simulated venue**.

A strategy decides what to trade. In this project, a scripted order generator supplies that decision. The execution engine checks whether a request can proceed, routes it to the venue and tracks what actually happened.

Consider an order for 100 units. The venue reports a fill of 30, repeats that report after a reconnect, then reports a new fill of 70. The engine must finish with 100 units filled, two recorded executions and zero remaining. It must also explain how it reached that state.

The prototype excludes live trading, exchange credentials, strategy development, market data analysis, a matching engine, distributed deployment and multi-venue routing. Hyperliquid is the reference venue for simulation and failure cases.

## 2. Implementation sequence

| Stage | Scope |
| --- | --- |
| 1. Fill accounting | Construct orders, apply fills, detect duplicates and reject conflicts and overfills. |
| 2. Order lifecycle | Replace the initial `Open` state with `Initialized`, add the lifecycle states and cancellation flag, then enforce transitions. |
| 3. Simulation | Connect order storage, dispatch, pre-trade checks and a simulated venue. |
| 4. Recovery | Replay recorded inputs and reconcile missing or conflicting reports. |
| 5. Performance | Establish a baseline, profile the slowest paths and compare one change at a time. |

The rest of this document describes the intended design. The first implementation allows fills immediately after construction. Once lifecycle checks are in place, fill tests must first move the order to an eligible state.

## 3. Architecture

```text
Order generator
    | commands
    v
Execution engine <----> Pre-trade risk checks
    |        ^ |
    |        | +------> Order store ----> Order state machine
    |        |
 requests  events
    |        |
    v        |
Simulated execution client
    |        ^
    v        |
Simulated venue
```

The engine processes one input at a time. A **command** requests an action. An **event** reports an outcome. Sending a command never proves that the venue accepted it.

| Component | Responsibility |
| --- | --- |
| Order generator | Supply repeatable order and cancellation scenarios. |
| Execution engine | Assign local order IDs, route commands and events, and coordinate recovery. |
| Pre-trade risk checks | Apply a small synchronous rule such as a maximum order quantity. Keep the rule separate from fill validation. |
| Order store | Find the order by ID and retain terminal orders for inspection and duplicate detection. |
| Order | Own its private fields, validate transitions and apply accepted changes. |
| Simulated execution client | Translate engine commands into venue requests and return venue reports to the engine. |
| Simulated venue | Produce scripted acknowledgements, fills, rejections, delays and duplicate reports. |

Processing stays single-threaded so tests can control event order. The simulator can delay a response across multiple inputs without introducing concurrency.

## 4. Order model

| Field | Meaning |
| --- | --- |
| `order_id` | Local identity for one order attempt. A retry after rejection gets a new ID. |
| `total_quantity` | Original positive quantity in integer units. |
| `filled_quantity` | Sum of all distinct fills applied to the order. |
| `trades` | Map from trade ID to the quantity of that execution. |
| `status` | Current lifecycle state. |
| `cancel_pending` | Whether a cancellation request is awaiting a response. Initially false. |

Compute remaining quantity as `total_quantity - filled_quantity`. Storing the cumulative fill makes this calculation constant time. The trade map uses memory proportional to the number of distinct executions and supports duplicate detection without scanning the history.

Account and instrument stay fixed for the simulation. Side and order type will be separate from lifecycle status when the simulator needs them.

## 5. Lifecycle and transitions

A new order starts in `Initialized`. Synchronous risk approval allows submission to proceed immediately. There is no separate state for receipt or approval.

| Current state | Input | Result |
| --- | --- | --- |
| `Initialized` | Risk check fails | `RejectedByRisk` |
| `Initialized` | Client confirms nothing was sent | `FailedToSend` |
| `Initialized` | Submission sent | `Submitted` |
| `Submitted` | Venue acknowledges acceptance | `Accepted` |
| `Submitted` | Venue rejects placement | `RejectedByExchange` |
| `Submitted`, `Accepted` or `PartiallyFilled` | Valid new fill | `PartiallyFilled` if quantity remains, otherwise `Filled` |
| `PartiallyFilled` or `Filled` | Delayed acceptance | Preserve status and fill history |
| `Submitted`, `Accepted` or `PartiallyFilled` | Venue confirms cancellation of the remainder | `Canceled`, retaining all fills |

A fill can arrive before the acknowledgement. It proves that execution occurred. An acknowledgement arriving later cannot undo that progress.

A lost response leaves the submission outcome uncertain. Keep the order under reconciliation and avoid resubmitting it as a new order until its outcome is known. Reserve `FailedToSend` for a confirmed failure before transmission.

### Cancellation

The engine accepts cancellation requests for `Submitted`, `Accepted` and `PartiallyFilled` orders. The exact timing of forwarding a request while `Submitted` remains open.

- Set `cancel_pending` when a cancel is sent. Suppress duplicate requests while one is outstanding. The execution status stays unchanged.
- Continue applying valid fills. If the last fill arrives first, set the status to `Filled` and retain the flag until the cancellation resolves.
- On cancellation rejection, clear the flag and preserve execution progress. Reconcile an ambiguous response before concluding what happened to the order.
- On confirmed cancellation of the remainder, clear the flag and preserve executed quantity. An order for 100 units canceled after 30 units filled has 70 unfilled units and zero working units.

## 6. Fill invariants and worked example

For each order, `filled_quantity` must equal the sum of the quantities in `trades` and must never exceed `total_quantity`. A rejected fill leaves **every field unchanged**.

Check positive quantity first. Look up the trade ID before checking remaining capacity so a previously applied fill can be replayed even after completion. An identical repeat succeeds without changing the order. A different quantity for a known ID is a conflict. For a new ID, validate remaining capacity before updating the cumulative quantity, status and trade history.

The following rows form one continuous scenario for an accepted order of 100 units.

| Trade ID | Quantity | Outcome | Filled | Remaining | Status |
| --- | ---: | --- | ---: | ---: | --- |
| 42 | 30 | Applied | 30 | 70 | `PartiallyFilled` |
| 42 | 30 | Duplicate ignored | 30 | 70 | `PartiallyFilled` |
| 42 | 50 | Conflict | 30 | 70 | `PartiallyFilled` |
| 43 | 71 | Overfill | 30 | 70 | `PartiallyFilled` |
| 44 | 70 | Applied | 100 | 0 | `Filled` |
| 44 | 70 | Duplicate ignored | 100 | 0 | `Filled` |

## 7. Replay and recovery

Replay answers “Can we reproduce our local state?” Record the ordered inputs and outcomes needed to reconstruct each order, including its trade history and cancellation state. Replay must avoid sending fresh venue commands. Compare reconstructed state with an uninterrupted run.

Reconciliation answers “Does our state agree with the venue?” After a missing response or conflicting report, query the simulated venue for order status and executions. Apply missing fills through the same duplicate checks. Keep unresolved discrepancies visible.

## 8. Verification and performance

| Layer | Evidence to collect |
| --- | --- |
| Unit tests | Valid and invalid creation, partial and full fills, duplicates, conflicting fills, overfills and zero quantities. Check exact errors and compare snapshots for unchanged state. |
| Lifecycle tests | Risk and venue rejection, failed transmission, fill before acknowledgement, duplicate cancellation and final fill during cancellation. |
| Integration tests | Drive commands through risk, storage and the simulated client. Verify that orders blocked by risk never reach the venue. |
| Recovery tests | Interrupt a scenario, replay it, then reconcile a missing fill. Repeating recovery must preserve the same state. |

### Benchmark boundaries

| Measurement | Start | End |
| --- | --- | --- |
| Fill handling | Enter `apply_fill` on a prepared order | Method returns |
| Submit or cancel | Command enters the engine | Request reaches the simulated client |
| Venue event processing | Report enters the engine | Local update or rejection is complete |
| Simulated round trip | Command enters the engine | Engine applies the corresponding venue response |

Include queueing after engine entry. Report simulated venue delay separately so a change in the simulator cannot be mistaken for a faster engine. Measure commands that stop locally, such as risk rejections, as separate cases.

### How to compare changes

1. Run correctness checks and establish a release-build baseline. Record the revision, hardware, Rust version, workload, input rate and sample count.
2. Measure steady traffic and bursts. Report p50, p95 and p99 latency by path, completed events per second, backlog and allocations per event.
3. Profile a bottleneck and write down why a proposed change might improve it. Change one thing, then replay the same timed inputs across repeated runs.
4. Verify equivalent outcomes and final state. Record the before-and-after results, including regressions and trade-offs, in the [README](README.md).

## 9. Open decisions for Hyperliquid simulation

These are refinement questions. The prototype makes no claim of full exchange compatibility.

1. **Identifiers.** How should local IDs map to Hyperliquid's optional 128-bit client order ID (`cloid`) and exchange order ID (`oid`)? The venue supports [cancellation by client ID](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/exchange-endpoint) and [status queries by either ID](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/info-endpoint#query-order-status-by-oid-or-cloid).
2. **Cancellation timing.** Within a consensus batch, Hyperliquid [processes cancels before GTC and IOC placements](https://hyperliquid.gitbook.io/hyperliquid-docs/hypercore/order-book). Should the engine forward a cancel immediately or retain the intent until placement is confirmed? If deferred, how will it distinguish queued intent from a request already sent?
3. **Ambiguous outcomes.** A [MissingOrder response](https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/error-responses) can have multiple causes. What evidence resolves it? How should a late fill be reconciled after cancellation confirmation?
4. **Venue data.** How should the client represent fractional quantities, prices and venue trade IDs without losing precision?

## 10. Design references

[NautilusTrader Execution](https://nautilustrader.io/docs/latest/concepts/execution/) informs component boundaries and recovery scenarios. [NautilusTrader Orders](https://nautilustrader.io/docs/latest/concepts/orders/) informs lifecycle and failure cases. The prototype uses its own smaller state machine.
