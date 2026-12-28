# ltrace

A timer on an L server sometimes takes half a second. Is the work expensive, or are the threads
waiting for each other? You cannot restart the server to find out, and the slow tick will not wait
while you add logging.

`ltrace` answers on the running L. It is one static Linux x86-64 binary that attaches to the probes
compiled into L, runs a tested bpftrace script (a *recipe*) and prints the answer in plain units:
ms, MB, rates, q functions, lock names. When it stops, it detaches and L runs on.

The recipes follow Brendan Gregg's methods:

- **workload**: what L is being asked to do, by whom, in which q functions.
- **USE**: for each resource, its **u**tilization (how busy), **s**aturation (is work queueing)
  and **e**rrors.
- **TSA**, thread state analysis: where each thread's time goes: running, waiting in the *run
  queue* (ready to run, but no CPU is free), idle, or blocked. Time away from a CPU is *off-CPU*
  time.
- Seven recipes also draw a *flame graph*: Gregg's picture of where samples or time pile up, by
  call stack.

**Needs:** Linux x86-64 with uprobes and BPF, root, and an L build with the current probe format
(an older L is refused before attaching). `conns`, and the peer columns of `clients` and `ipc`, need
an L that also carries the conn probes: on one without them `conns` is refused before attaching and
the other two run without the columns. `setup` installs the tracer, bpftrace 0.27.1, if the host
lacks it.

**A client or an embedding host** (a program linking `libl.so` or `libembedl.so`, not the L binary)
is an L too: ltrace finds the library in the process's maps and traces that. `leak`, `heap` and
your own scripts on the `sdk__*` and `heap__grow` probes work against a `libl` client (`heap`
without its eval column: a client runs no q), and so do `cpu` and `ipc`. The recipes that read the
engine's probes (`eval__*`, `lock__*`), which `libl` does not carry, are refused before attaching,
naming the probe. A host linking `libembedl` carries the engine's probes, so the recipes run there
too.

## Install

```sh
curl -fsSLo ltrace https://github.com/l-labs/ltrace/releases/download/v0.4.2/ltrace-x86_64
echo "5fa2f8cef478a7d43e8209aa7700531bfeccdfa9891a8bc1e80e3d843706b871  ltrace" | sha256sum -c
chmod +x ltrace
sudo ./ltrace setup           # check the host; install bpftrace 0.27.1 if none works
sudo ./ltrace evals 10        # queries over 50 ms for 10 s, then latency by kind, counts by handle
./ltrace help                 # every recipe, by method (no root)
```

Always type `./ltrace`, with the path. Many distributions ship an unrelated `ltrace` (a library
call tracer), and `sudo ltrace` finds that one first.

### What `setup` installs

`ltrace` runs its recipes with bpftrace, and the recipes need bpftrace 0.27.1 or newer. Older
versions cannot parse them (Ubuntu 24.04 ships 0.20.2), and before 0.23.3 bpftrace drops `count()`
and `sum()` hits when two CPUs create the same map key at once, so the numbers come out low. If the
host has no working bpftrace 0.27.1 or newer, `sudo ./ltrace setup`:

1. **downloads** bpftrace's official static release, `bpftrace-x86_64` v0.27.1, from
   [github.com/bpftrace/bpftrace](https://github.com/bpftrace/bpftrace/releases/tag/v0.27.1). It is
   195 MB because it is one self-contained AppImage: bpftrace together with the LLVM/Clang compiler
   and the libraries it builds each BPF program with;
2. **checks** its SHA-256 against the pin built into `ltrace`, and installs nothing if it differs;
3. **unpacks** it once into `/var/cache/ltrace` (root-owned, mode 0755), so no FUSE is needed. That
   takes 596 MB, and about 800 MB while unpacking, when the download and the unpacked tree both
   exist. The download is deleted afterwards.

It installs nothing else: no packages, no services, nothing outside `/var/cache/ltrace`. Each
recipe runs the cached bpftrace in a private mount namespace. To remove it: `sudo rm -rf
/var/cache/ltrace`. If a bpftrace 0.27.1 or newer is already on `PATH`, `setup` uses it and installs
nothing; to use another one, `sudo LTRACE_BPFTRACE=/path/to/bpftrace ./ltrace ...`. Offline
install and every check: [Setup details](#setup-details-and-requirements).

## The first minute

On a slow L, three short runs of ten seconds or less:

```sh
sudo ./ltrace errors 10       # is anything failing, even errors the q code traps?
sudo ./ltrace clients 10      # who is asking: which handle, script, console or timer?
sudo ./ltrace tsa 5           # where each thread's time goes, and which recipe to run next
```

- **Seconds** stop the run and print its tables; the count starts at launch, so about the first
  second goes to attaching. Several tracers starting on one L at once take longer (over 2.5 s with
  two or three sessions); what happens before a run attaches is not seen. Without a number, Ctrl-C
  stops it.
- **Output** comes in three kinds. A named line the moment something notable happens (`SLOW`,
  `GROW`, `WHOLE`, `ERR`, `LOAD`, `READ`, `LONG WAIT`, `SLOW DOOR`; the first 20 per 5 s, then a
  count). A periodic line, every 5 s (`top` 2 s, `cpu` 1 s), printed only while there is activity,
  except `tsa`, which prints its header every 5 s even when L is idle; `off` prints none. Then, at
  stop, tables: histograms and top-N maps, with units in their names.
- **Several L processes**: `ltrace` lists them and attaches to none. Put the PID first:
  `sudo ./ltrace 3000417 tsa 5`. L tells you its PID: `.z.i`.
- `./ltrace help RECIPE` says what one recipe asks, how to read it and what it costs.

## A walk-through: the half-second timer

A server started with `-s 8` runs a timer that builds new symbols in parallel
(`` {`$string x+til 5000} peach 64?1000000000 ``). Some ticks take half a second. Thread state
analysis, on a Zen 4 host:

```text
$ sudo ./ltrace 744409 tsa 7
00:02:39  SLOW 559 ms: run 41% lock 58%  (tick)
00:02:39  SLOW 101 ms: run 35% lock 63%  (tick)
00:02:43  %          run runq idle lock poll file fault child sleep other
  main         26    0   59   12    0    0    0    0    0    0
  pool ( 7)    26    0   59   13    0    0    0    0    0    0

== Per thread: ms seen, then % per class; open ms: off CPU at stop
  tid      role       ms   run runq idle lock poll file fault child sleep other  open
  744412   pool     5703    27    0   59   11    0    0    0    0    0    1     0
  744409   main     5704    28    0   58   11    0    0    0    0    0    1     0
...
largest (idle aside): run; next: cpu: what runs
```

**Read the SLOW lines first.** Each splits one slow top-level evaluation on the main thread by
state. The 559 ms tick spent 58% of its time, about 320 ms, waiting on a lock; the 101 ms tick,
63%.

**Then the summary, with care.** The 5 s rows and the last line cover every thread for the whole
run, the quiet time between ticks included, so there `run` is the largest class and `tsa`
suggests `cpu`. That answers "what do the threads do all day". The question was "why is this tick
slow", and for the slow ticks the answer is the lock: a tenth of every thread's time
(`lock` 12, 13), but more than half of a slow tick's.

**Name the lock.** For `lock`, `tsa`'s next step is `locks`, then `off`:

```sh
sudo ./ltrace 744409 locks 10
```

`locks` prints a `LONG WAIT` line for each wait over 10 ms, with the lock's name and the waiting
q stack, and at stop the waits and time by lock and q stack. In this workload, look for `sym`,
the symbol table: the main thread and its seven workers are all making new symbols at once. `off` shows
which q function blocks, and where in the kernel:

```sh
sudo ./ltrace 744409 off 10 | ./ltrace svg > off.svg
```

**What to do.** The fix is in the q code, not in L's settings: make the symbols once, outside the
parallel step, or keep the values as strings. Then run `tsa` again under the same load and
compare the SLOW lines.

## Recipes

Grouped as `./ltrace help` lists them, each with a run and how to read it in
[Every tool, with a real run](#every-tool-with-a-real-run). Cost is per event, so it grows with
the event rate; the [costs](#what-a-recipe-costs) section has the measurements.

**Workload: what is L being asked to do?**

| recipe | question | cost | flame graph |
|---|---|---|---|
| `top` | What is L doing now? Every 2 s of activity: evals, top q functions, heap growth, errors, decodes, pool, doors, lock waits; session totals at stop. | high | |
| `evals` | Which queries take over 50 ms, how is latency spread by kind (sync, async, script, console, http, timer), and how many evals came from each handle? | low to moderate | |
| `clients` | Which source (a client handle, a script, the console, a timer) keeps L busiest: evals, busy ms, share? With the conn probes, each handle's peer and transport. | low to moderate | |
| `conns` | Who connects, from where, over what (tcp, uds, shm, rdma), how long do links live, and which end ends them? Churn per second; why counts (hclose, one-shot, died) by peer. | low | |
| `calls` | Which q functions take the most time (self and inclusive), and which have a slow single call? L's own functions are listed apart. | high | |
| `bangs` | Which `-N!` doors are hot or slow, and which q function calls them? | high | |

**USE: is a resource busy, saturated or failing?**

| recipe | question | cost | flame graph |
|---|---|---|---|
| `errors` | Which errors does L raise, even ones `@[...]` traps, from which q stack and evaluation? | low to moderate | |
| `heap` | Is L's heap growing, how fast, small chunks or large blocks, and which q stack grew it? | low to moderate | KB grown |
| `leak` | Which large mappings did L take and not give back, at what C site and q stack? Works on a client (`libl`). | low | |
| `files` | Where do `\l` loads and file and column reads spend their time? Which reads take over 5 ms? | low | read ns |
| `decodes` | Which compressed columns does L decode, and which does it decode whole (1000 lanes or more)? | high on a compressed database | decode ns |
| `pool` | Is the `-s N` worker pool busy, idle or skewed across slots? | high under parallel load | |
| `locks` | Which of L's internal locks do threads wait on, for how long, from which q stack? | only on a contended wait | wait ns |
| `ipc` | Which sockets move bytes, fill up (a send that gets `EAGAIN`), hit EOF or fail? With the conn probes, each handle's peer, and the shm and rdma links whose bytes no socket carries. | moderate, host-wide | |
| `faults` | Which q functions fault pages in: new memory, or mapped columns? Major faults listed apart. | low to moderate | faults |

**TSA: where does each thread's time go?**

| recipe | question | cost | flame graph |
|---|---|---|---|
| `tsa` | How much of each thread's time is running, queued, idle or blocked, and on what? Which recipe next? | moderate, host-wide | |
| `cpu` | Which q functions use the CPU, and how busy are main and the pool, every second? | low to moderate | samples |
| `off` | Where does work block, in which q function and kernel path? | high: keep it to 10 s | blocked ns |

Words the recipes use:

- A **`-N!` door** is one of L's numbered system functions, called as `-N!x` (`-16!x`, say).
  `bangs` reports `-16!` as 16 and `0N!` as -2147483648.
- A **slot** is a place in a parallel wave, not a thread. Slot 0 is the main thread's own chunk;
  a chunk the main thread takes from a worker keeps its slot.
- A **lane** is one element of a column.
- **Lock names**: `sym` symbol table, `mx` mapped-column arena, `mc` file-map cache, `sd` a
  database's symbol files, `et` enum tables, `mg` large-block cache, `fcw` working directory,
  `fkp` file-path table, `frp` path-prefix memo, `x4pc` compression plan cache, `sh`
  small blocks that other threads freed.

The file stems (`eval_latency`, `workload`, `function_time`) work as recipe names too.

```text
$ ./ltrace help evals
evals (recipes/eval_latency.bt)
asks: Which queries are slow (>50ms)? Eval latency by kind, handle?
read: SLOW line: ms, kind, hN, text; 5s line: evals/s, avg, max.
cost: Low-moderate: one eval__done per eval, about 2.3 us each.
run:  sudo ./ltrace evals 10  (or Ctrl-C)
```

## Every tool, with a real run

Each recipe in `./ltrace help` order, then `list`, `setup`, `svg` and `fold`: what it asks, a real
run on a test server, and how to read each line. Every tool has a captured run. Output is as
printed; `...` marks lines left out, and `PID` in a command stands for the L process ID where the
capture hid it.

Ten whole cases, each a problem found from start to finish, are in
[`examples/`](examples/README.md): the workload, the exact commands, the raw output of every recipe
run, and a note on the line that gives the answer away.

Read every recipe this way:

- **PID and seconds.** Leave the PID out when one L runs; leave the seconds out and Ctrl-C stops.
  The seconds count from launch, tracer startup included.
- **Periodic lines cover their own interval.** Work after the last one appears only in the tables
  printed at stop, so those totals are usually larger.
- **A *q stack*** is the thread's active q functions, outermost first, joined by `;`, L's own
  functions left out, at most 255 bytes. Read it left to right; the last function is where to
  start. `(top level)` means main is running none of your functions.
- **Tables** print smallest first, so the largest row is at the bottom (`clients` prints its
  rows unsorted); a map name such as `@read_us` carries its unit. A histogram row `[lo, hi)`
  counts values from `lo` up to, not including, `hi`; `K` is 1024. `us` is microseconds. Read a
  histogram's count, not its bar: the bar is only a rough guide.
- **Thresholds are yours.** A count or a time means little alone: compare it with the same
  workload on a normal day.

### `top`

What is keeping L busy right now? Every 2 s of activity, `top` prints one line per probe family
that fired, and session totals at stop. It hooks every q lambda's return, so keep runs short.

```sh
sudo ./ltrace 336953 top 8
```

```text
ltrace: top on L 336953 for 8s; Ctrl-C stops and prints
Attached 11 probes
-- 04:21:37
evals    10 (5/s)  avg 194 us  max 236 us: (tick)
q fns    140 calls; top by inclusive us:
@fn_us[g]: 35
@fn_us[{sum til x}]: 80
@fn_us[{1+`a}]: 132
@fn_us[f]: 430
@fn_us[.z.ts]: 1890
errors   10  latest 'type  in .z.ts;{1+`a}
pool     4 slots  40 tasks  busy 0.0%
-- 04:21:39
...
-- 04:21:41
...

== Session: 37 evals
Your q functions, by inclusive us
@s_fn_us[{x}]: 12
@s_fn_us[{x%0}]: 17
@s_fn_us[g]: 131
@s_fn_us[{sum til x}]: 296
@s_fn_us[{1+`a}]: 504
@s_fn_us[f]: 1585
@s_fn_us[.z.ts]: 7191
Heap grown (KB), by q stack
Errors, by text and q stack
@s_errors[type, .z.ts;{1+`a}]: 37
```

- **`-- 04:21:37`** opens a 2 s block, printed only when a probe fired; inside it, only the
  families that fired get a line.
- **`evals`**: evaluations finished in the 2 s (queries, messages, console and script lines, HTTP
  requests, timer ticks): count, rate (count / 2), mean and slowest, then up to 80 bytes of the
  slowest one's text. `(tick)` is a `.z.ts` timer tick.
- **`q fns`**: calls to your q functions in the 2 s, then the five largest by *inclusive* time
  (callees included). Rows overlap, so they do not add up, and the table does not say who called
  whom: `.z.ts` took 1890 us across its calls. A function bound to a global shows its name, else
  up to 64 bytes of its text. L's own functions are left out, and primitives (`+`, `sum`) are not
  lambdas, so they never appear.
- **`errors`**: errors raised in the 2 s, trapped ones included, with the latest text and its q
  stack. Ten errors beside ten evals: `top` cannot tell whether each eval raised once, nor
  whether a handler caught them.
- **`pool`**: `slots` is the highest slot seen this session + 1 (see [slot](#recipes)); `tasks`
  the parallel chunks finished in the 2 s; `busy` their total time over slots x 2 s, truncated to
  0.1%. `0.0%` here means 40 real but tiny tasks, together under 8 ms.
- **Not printed here**: `heap` (KB grown from the system, growths, heap MB, the latest q stack),
  `decodes` (count, whole columns of 1000 lanes or more, lanes), `doors` (`-N!` calls and us;
  door 52, the mark door, left out) and `locks` (contended waits and us). None fired in the
  printed blocks.
- **`== Session: 37 evals`**: the whole run: 30 in the three blocks, 7 after the last.
- **`Your q functions`**: the top ten for the session, so `{x}` and `{x%0}`, too small for a 2 s
  top five, appear.
- **`Heap grown`** is empty: L grew no heap in the whole run; it reused its memory.
- **`Errors, by text and q stack`**: the top ten pairs, text without its `'`. L raised `'type`
  37 times in ``.z.ts;{1+`a}``, the same as the eval count.

**Next.** For the errors, `errors` names the evaluation; check whether the error is intended or
trapped before changing ``{1+`a}``. For slow evals, `evals`, `clients` or `tsa`. For a hot
function, `calls` separates self time from inclusive time; `cpu` samples. For `heap`, `decodes`,
`doors` or `locks`, the recipe of that name (`bangs` for doors).

**Cost:** high: `function__return` fires on every q lambda call.

### `evals`

Which evaluations take over 50 ms? At stop: the latency spread by kind, and evaluation counts by
handle and kind. An *evaluation* is one thing L runs: a client message, a console or script line,
an HTTP request or a `.z.ts` timer tick. Captured on a `-s 4` server with a 200 ms timer, while
`do[25; x:asc 3000000?1.0]` was typed at its console:

```sh
sudo ./ltrace 333273 evals 8
```

```text
ltrace: evals on L 333273 for 8s; Ctrl-C stops and prints
Attached 4 probes
04:18:53  SLOW     413 ms  console h0    do[25; x:asc 3000000?1.0]
04:18:56  evals 25 (5/s)  avg 16557 us  max 413727 us: do[25; x:asc 3000000?1.0]

== Eval latency (us), by kind
@latency_us[console]:
[64, 128)              1 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[128, 256)             0 |                                                    |
[256, 512)             0 |                                                    |
[512, 1K)              0 |                                                    |
[1K, 2K)               0 |                                                    |
[2K, 4K)               0 |                                                    |
[4K, 8K)               0 |                                                    |
[8K, 16K)              0 |                                                    |
[16K, 32K)             0 |                                                    |
[32K, 64K)             0 |                                                    |
[64K, 128K)            0 |                                                    |
[128K, 256K)           0 |                                                    |
[256K, 512K)           1 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|

@latency_us[timer]:
[1]                    1 |@                                                   |
[2, 4)                 7 |@@@@@@@@@@@@@                                       |
[4, 8)                27 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[8, 16)                1 |@                                                   |


== Evals, by handle and kind
@evals[0, console]: 2
@evals[0, timer]: 36

== Slow evals (>50ms), by total ms
@slow_ms[do[25; x:asc 3000000?1.0]]: 413
```

- **`Attached 4 probes`**: the start, evaluation-done, 5 s interval and stop probes.
- **`SLOW`**: printed as each evaluation over 50 ms finishes: the time, ms (truncated: 413727 us
  is `413`), the kind, the handle and up to 127 bytes of the text.
  - Kinds: `sync` and `async` (client messages), `script`, `console`, `http`, and `timer`, whose
    text is `(tick)`. A binary client message reads `(binary)`.
  - `hN` is the client's socket (what `.z.w` returns) for `sync`, `async` and `http`; `h0` for a
    script, the console and the timer.
  - The first 20 per 5 s get a line, then `(+N more SLOW)` under the 5 s line; all are counted.
- **`04:18:56  evals 25 (5/s)  avg 16557 us  max 413727 us: ...`**: every 5 s while evaluations
  finish: count, rate (count / 5), mean and slowest, then the slowest one's text. The 413727 us
  evaluation is almost the entire mean; the other 24 averaged under 10 us. The tables hold 38
  (2 + 36): 13 more finished after this line, before the stop.
- **`== Eval latency (us), by kind`**: every timed evaluation in the run. Read the count before
  `|`; the bars are only a rough guide (both console rows hold 1). Console: one line under 128 us
  and the 413 ms loop in `[256K, 512K)`. Timer: 36 ticks, all from 1 to 15 us.
- **`== Evals, by handle and kind`**: whole-run counts by handle and kind. Here only local work,
  handle 0; a client shows under its socket number, which a later client can reuse.
- **`== Slow evals (>50ms), by total ms`**: the top 10 texts over 50 ms by total ms. Rows group
  by the captured text, so different queries with the same first 127 bytes, or the same
  `(binary)` label, share a row. A large total can be one slow evaluation or many: check the
  `SLOW` lines for repeats.

An evaluation begun before attach is skipped; a nested one (each line of a `\l`) is timed on its
own.

**Next.** Reproduce the slowdown under `tsa`, which splits each slow top-level evaluation on the
main thread into `run`, `runq`, `idle`, `lock`, `poll`, `file`, `fault`, `child`, `sleep` and
`other`. If `run` leads, `cpu` shows where the CPU goes; `calls` times your q functions, self
(excluding the functions they call) and inclusive (including them), primitives aside. Many fast
evaluations that add up without a `SLOW` line: `clients`. A slow client handle: `clients` and
`ipc`; script loads and reads `files`; blocking `locks` or `off`; failures `errors`. Another
threshold: copy `recipes/eval_latency.bt`, change `50000000` (ns) and the `>50ms` heading, and
run `sudo ./ltrace 333273 my.bt 8`.

**Cost:** low to moderate: one `eval__done` per evaluation, about 2.3 us each.

### `clients`

Which source accounts for the most evaluation time, and with what? A *source* is a kind and a
handle: a client's socket `hN` (what `.z.w` returns) for `sync`, `async` and `http`, and `h0` for a
`script`, the `console` and the `timer`. Run it before profiling single queries. Captured on a
`-s 4` server with a 200 ms timer, fed `do[300; sum til 300000]` on its console every 0.5 s:

```sh
sudo ./ltrace PID clients 10
```

```text
ltrace: clients on L PID for 10s; Ctrl-C stops and prints
Attached 5 probes
04:17:56  SOURCE          EVALS     /S  BUSY MS  SHARE   MAX MS  SLOWEST
  timer    h0          25      5        3    80%        0  (tick)
  console  h0          10      2        0    19%        0  do[300; sum til 300000]

== Session, by source
  SOURCE          EVALS  BUSY MS  SHARE   MAX MS  SLOWEST
  console  h0          19        1    19%        0  do[300; sum til 300000]
  timer    h0          48        5    80%        0  (tick)
```

- **`PID`** stands for the L process ID, hidden in this capture. `Attached 5 probes`: start, stop,
  the 5 s interval, and L's evaluation start and done probes.
- **`04:17:56  SOURCE ...`**: the time the table printed, every 5 s while top-level evaluations
  finish. One row per source; a client sending both `sync` and `async` gets two. Neither table is
  sorted: compare `BUSY MS` across rows.
  - `EVALS` and `/S` (count / 5): top-level evaluations only. A nested one (a line of a client's
    `\l`) is charged to its top-level source. One begun before attach is skipped entirely; one
    started while tracing appears only when it finishes.
  - `BUSY MS`: the full durations of the evaluations that *finished* in these 5 s, including time
    before the window began, truncated to ms (`0` means under 1 ms). So it can pass 5000 without
    sustained overload: look for repeated high totals.
  - `SHARE`: the source's part of all busy time in the window, from ns, truncated: `console`
    reads 19% beside `0` ms, and the rows sum to 99%. It is a share of busy time, not of a CPU:
    L was busy a few ms of the 5000 here.
  - `MAX MS`: the source's slowest single evaluation; `SLOWEST`: up to 59 bytes of its text (the
    latest on a tie). `(tick)` is a timer tick, `(binary)` a binary client message. The slowest
    console line summed 0 to 299999 300 times: all 300 repeats are one evaluation.
- **`== Session, by source`**: the same for the whole run, without `/S`: timer 48 evaluations
  (23 after the 5 s table), console 19 (9 after). A closed handle's number can be reused, so over
  a long run one `hN` row can hold several connections.

Look closer when one source takes far more `BUSY MS` than on a normal day, when `/S` jumps while
`MAX MS` stays small (a burst of short evaluations), or when `MAX MS` is high on few `EVALS` (one
heavy evaluation holds up the rest; `SLOWEST` names it).

**Next.** Start with the source with the largest `BUSY MS`; `SLOWEST` is only its longest single
evaluation, which may explain little of the total. `evals` prints the first 20 evaluations over
50 ms per 5 s, then a count, and at stop the latency by kind in us (useful when `MAX MS` reads
0); unlike `clients`, it times nested evaluations on their own. `calls` (time per q function,
excluding and including the functions it calls) or `cpu` find where the q code spends it; `tsa`
whether threads run, queue, wait on a lock or block. A busy client handle: `ipc` under the same
handle number; `errors` for repeated failures (client logs confirm retries). To name the peer
behind `hN` on an L without the conn probes, log `.z.w`, the address `.z.a` and the user `.z.u` in
`.z.pg`, `.z.ps`, `.z.ph` or `.z.pp`. If timer work materially affects latency, shorten `.z.ts` or lengthen `\t`; here it took
5 ms in the whole run.

**With the conn probes.** On an L that carries `conn__open` and `conn__close`, `clients` also names
each client handle's link: `PEER`, the other end (`a.b.c.d:port` over tcp and rdma, `unix:PID` over
a Unix socket or a shared memory ring), and `TR`, its transport. A busy tcp client and a shm one,
with a link that opened before the attach (`?` until it closes; its close names it) and the link
that then reused its handle, `h5`:

```text
ltrace: clients on L 2823413 for 11s; Ctrl-C stops and prints
Attached 8 probes
07:47:17  SOURCE          PEER                   TR   EVALS     /S  BUSY MS  SHARE   MAX MS  SLOWEST
...
  sync     h7     unix:2823638           shm     9269   1853       12     5%        0  sum til 100000
  sync     h6     127.0.0.1:41226        tcp    18539   3707      222    94%        0  count string til 1000
  sync     h5     unix:2823423           uds       20      4        0     0%        0  sum til 1000
  sync     h5     127.0.0.1:41240        tcp        3      0        0     0%        0  1+1
```

With the probes a client source is a link, not a handle number: when a new link reuses `h5`, it
gets its own row, beside the earlier link's, each with its own peer, evals and busy time. An eval
is charged to the link open when it starts, so one that closes its own link (`hclose .z.w`) stays
on that link. Work with no open link seen (a link opened before the attach) goes to an unnamed `?`
row until that link's close names it; work after that starts a fresh `?` row. Only `sync` and
`async` rows show a peer: an `http` source never takes an IPC link's name. Without the probes the columns are left out and the
rows are per handle number, as before. Each row is a map key: the recipe raises bpftrace's limit
to 65536 keys a map (see [Limits](#limits)).

**Cost:** low to moderate: `eval__start` and `eval__done`, two events an eval; with the conn
probes, two more a link.

### `conns`

Who connects, from where, over what, for how long, and which end ends each link? It reads two
probes: `conn__open` fires at each end of a link once its transport is final, `conn__close` as it
is torn down. Needs an L with the conn probes; on one without them it is refused before attaching
(`ltrace: conns needs an L build with the conn__open probe`). Captured on a server while one client
was killed with `kill -9`, one asked the server to `hclose` it, one opened before the attach, and
one dialled a tcp, a uds and a shm link and eight one-shots (the whole case, with the dialler's
view, is [examples/11_conns](examples/11_conns/NOTE.md)):

```sh
sudo ./ltrace 1204864 conns 13
```

```text
ltrace: conns on L 1204864 for 13s; Ctrl-C stops and prints
Attached 5 probes
07:02:48  OPEN   127.0.0.1:58816        tcp  in  ubuntu   h6
07:02:48  OPEN   unix:1205403           shm  in  ubuntu   h7
07:02:48  CLOSE  unix:1205403           shm  in  hclose   h7     lived 184 us
07:02:50  CLOSE  127.0.0.1:58816        tcp  in  died     h6     lived 2495710 us
07:02:50  CLOSE  unix:1205007           uds  ?   died     h5     (opened before attach)
07:02:50  OPEN   127.0.0.1:58824        tcp  in  ubuntu   h5
07:02:50  OPEN   unix:1205299           uds  in  ubuntu   h6
07:02:50  OPEN   unix:1205299           shm  in  ubuntu   h7
07:02:50  OPEN   127.0.0.1:58838        tcp  in  ubuntu   h8
07:02:50  CLOSE  127.0.0.1:58838        tcp  in  died     h8     lived 116 us
07:02:50  OPEN   127.0.0.1:58840        tcp  in  ubuntu   h8
07:02:50  CLOSE  127.0.0.1:58840        tcp  in  died     h8     lived 86 us
07:02:50  OPEN   127.0.0.1:58854        tcp  in  ubuntu   h8
07:02:50  CLOSE  127.0.0.1:58854        tcp  in  died     h8     lived 85 us
07:02:50  OPEN   127.0.0.1:58868        tcp  in  ubuntu   h8
07:02:50  CLOSE  127.0.0.1:58868        tcp  in  died     h8     lived 83 us
07:02:50  OPEN   127.0.0.1:58880        tcp  in  ubuntu   h8
07:02:50  CLOSE  127.0.0.1:58880        tcp  in  died     h8     lived 83 us
07:02:50  OPEN   unix:1205299           uds  in  ubuntu   h8
07:02:50  CLOSE  unix:1205299           uds  in  died     h8     lived 76 us
07:02:52  opens 13  closes 14  live 0  churn 5/s
  (+7 more OPEN/CLOSE)

== Links, by peer, transport and side (in accepted, out dialled, ? opened before attach)
  PEER                   TR   SIDE  OPENS CLOSES   OPEN  HCLOSE ONE-SHOT   DIED  SHORTEST US
  unix:1205007           uds  ?         0      1      0       0        0      1            -
  127.0.0.1              tcp  in        7      7      0       0        0      7           83
  unix:1205299           uds  in        4      4      0       0        0      4           44
  unix:1205403           shm  in        1      1      0       1        0      0          184
  unix:1205299           shm  in        1      1      0       0        0      1         1868

== Link lifetimes (us), by transport (links opened since attach)
...
@lifetime_us[tcp]:
[64, 128)              5 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[256K, 512K)           1 |@@@@@@@@@@                                          |
[2M, 4M)               1 |@@@@@@@@@@                                          |

== Peers with the most links under 10 ms
@under_10ms[unix:1205403, shm]: 1
@under_10ms[unix:1205299, shm]: 1
@under_10ms[unix:1205299, uds]: 4
@under_10ms[127.0.0.1, tcp]: 5
```

- **`OPEN` and `CLOSE` lines**, the first 20 in each 5 s, then `(+N more OPEN/CLOSE)`, at stop
  too: the peer, the transport (`tcp`, `uds`, `shm` a same-host ring, `rdma`), the side (`in`
  accepted, `out` dialled, `?` opened before the attach), a word and this end's handle. An `OPEN`'s
  word is the login user on the accepting end, `one-shot` on a `` `:host:port "msg" `` call's
  dialling end (blank on its other links). A `CLOSE`'s word says why: `hclose` (closed here), `one-shot` (a one-shot's own close), `died` (the other end
  closed it, or a send or receive failed: `errors` names the failure); then its life, or
  `(opened before attach)`, which is never timed.
- **The 5 s line**: opens and closes in the 5 s, links `live` (opened since the attach and still
  open) and churn, (opens + closes) / 5.
- **`== Links, by peer, transport and side`**: the session. An accepted tcp or rdma link's port is
  the client's ephemeral one, so those rows key by address alone (`127.0.0.1`: seven links, all
  `died` here); a dialled one keeps the server's port; a Unix peer is `unix:PID`, the other L's
  process id. `OPEN` is opens minus closes, the links still open; a `?` row reads 0, since its
  opens were never seen. `SHORTEST US` is the shortest life (`-` untimed).
- **`== Link lifetimes`**: a histogram per transport, us, of links opened since the attach. The
  two long tcp lives are the killed client (2.5 s) and the dialler's own link (0.5 s).
- **`== Peers with the most links under 10 ms`**: the churners: who opens links that close at once.

The server sees each of its client's one-shots as an accepted link that `died`: only the dialling
end can tell a one-shot. Process exit closes nothing: a link open when L exits has no `CLOSE`.

**Next.** A peer with many short links: make it keep one link (`hopen` once), or find why its
links die (`errors` on both ends for `'snd`, `'rcv`, `'close`). Many links `died` on a server
whose clients should stay: `errors` and the clients' logs. A link that lives far longer than its
work: `clients` shows what it sends. `.Q.hinfo .z.H` lists the links open now, the ones opened
before the attach included.

**Cost:** low: `conn__open` and `conn__close`, two events in a link's life.

### `calls`

Which q functions take the most elapsed time, run most often, or have unusually slow calls? It
times every call of a *q lambda* (a `{...}` function; primitives such as `+` and `sum` are not
lambdas). *Self* time leaves out the lambdas a function calls; *inclusive* time keeps them.
Captured on a server whose 200 ms `.z.ts` calls `h`, which runs `g` three times; `g` calls `f` on
`til 2000`, and `f` sums squares:

```sh
sudo ./ltrace 336502 calls 6
```

```text
ltrace: calls on L 336502 for 6s; Ctrl-C stops and prints
Attached 5 probes
04:21:42  264 q calls (52/s)

== Your q functions, by self (exclusive) us
@self_us[.z.ts]: 165
@self_us[f]: 247
@self_us[h]: 258
@self_us[g]: 693

== Your q functions, by calls
@calls[h]: 27
@calls[.z.ts]: 27
@calls[f]: 81
@calls[g]: 81

== Your q functions, by inclusive us
@incl_us[f]: 247
@incl_us[g]: 1102
@incl_us[h]: 1361
@incl_us[.z.ts]: 1526

== Spikiest: slowest single call (us)
@max_us[f]: 8
@max_us[g]: 45
@max_us[h]: 63
@max_us[.z.ts]: 70

== L's own functions, by self us
@own_self_us[.q.til]: 161

== Latency (us) of your q functions (inclusive, per call)
@lat_us[.z.ts]:
[32, 64)              25 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[64, 128)              2 |@@@@                                                |

@lat_us[h]:
[32, 64)              27 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|

@lat_us[f]:
[0]                   53 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[1]                    1 |                                                    |
[2, 4)                 0 |                                                    |
[4, 8)                22 |@@@@@@@@@@@@@@@@@@@@@@@                             |
[8, 16)                5 |@@@@                                                |

@lat_us[g]:
[2, 4)                51 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[4, 8)                 3 |@@@                                                 |
[8, 16)                0 |                                                    |
[16, 32)               8 |@@@@@@@@                                            |
[32, 64)              19 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
```

Times are elapsed wall time in us, so they include time blocked or waiting for a CPU, summed in
ns so that sub-microsecond calls still add up. A function bound to a global shows its name, else
up to 127 bytes of its text. Counts are of completed, traced calls: one running at attach is
skipped.

- **`Attached 5 probes`**: the function entry and return probes, the 5 s interval, start, stop.
- **`04:21:42  264 q calls (52/s)`**: every completed lambda call in those 5 s, L's own included.
  The stop tables cover the whole run and `@calls` leaves L's own out, so the two counts do not
  reconcile directly.
- **`@self_us`**: the top 15 by self time. A primitive's time stays in its caller's self time.
  `g` leads with 693 us.
- **`@calls`**: the top 15 by calls: 27 ticks made 27 calls each to `.z.ts` and `h`, 81 each to
  `g` and `f`. An each, over or scan over a typed vector fires once for the whole run (in `peach`,
  once per chunk).
- **`@incl_us`**: the top 15 by inclusive time. Rows overlap and do not add up: `.z.ts` (1526)
  holds `h` (1361, so 165 self), `h` holds `g` (1102, so 258 self), and `g` holds `f` (247) and
  `.q.til` (161), so 693 self, give or take truncation. The table does not say who called whom:
  that nesting comes from the known workload. A recursive function counts once per level.
- **`@max_us`**: the five slowest single calls. Against the mean (`@incl_us / @calls`), `.z.ts`
  (70 vs about 57 us) and `h` (63 vs about 50) are steady; `g` (45 vs about 14) and `f` (8 vs
  about 3) vary more.
- **`@own_self_us`**: the top five of L's own functions (`.q.*`, `k){...}`), listed apart so they
  do not bury yours. `.q.til`'s 161 us is already out of `g`'s self time.
- **`@lat_us`**: per-call inclusive latency of up to ten functions. `[0]` is under 1 us, `[1]` 1
  to under 2 us. Read the number first: `f`'s `[1]` row holds 1 with an empty bar, and bars are
  only a rough guide. `.z.ts` and `h` sit almost all in `[32, 64)`; `f` and `g` split into a fast
  group and a slow one (`g`: 54 calls under 8 us, 27 from 16 to 63 us).

Compare with the same workload on a normal day. If total self time rises, compare `@self_us /
@calls` with the baseline to tell slower calls from more calls. A wide gap between inclusive and
self time: look in the function's source for callees with high self time. A slowest call far above
the bulk of `@lat_us`, or a new slow group, means some calls stall or get different inputs.

**Next.** `calls` reports elapsed time: `tsa` shows where threads spend theirs (it does not name
functions), `cpu` which functions use the CPU and `off` where they block. `evals` (slow
evaluations) and `clients` (busy sources) tie the time to the workload; by what the function does,
`locks`, `files`, `decodes`, `heap`, `bangs`, `pool` or `errors`. In q: for many calls to a small
function, apply it to a whole vector instead of each item, and move work that gives the same result
every time out of the loop (here `til 2000` on every `g` call); for high self time, push the work
into vector primitives; for a spiky function, find what separates its slow calls (input size,
allocation, contention). On a large code base, raise the map limit:
`sudo BPFTRACE_MAX_MAP_KEYS=65536 ./ltrace calls 10`.

**Cost:** high: fires on every q lambda call; keep runs short, e.g. `sudo ./ltrace calls 10`.

### `bangs`

Which `-N!` doors are hot or slow, and which q function calls them? A *door* is one of L's numbered
system functions: `-8!` serializes a value to bytes, `-9!` turns bytes back into a value, `0N!`
prints. Captured on a `-s 4` server whose 200 ms timer runs `-8!` on `til 200000`, then `-9!` on
the bytes:

```sh
sudo ./ltrace PID bangs 6
```

```text
ltrace: bangs on L PID for 6s; Ctrl-C stops and prints
Attached 7 probes
04:17:19  doors 48 (9/s)  3497 us

== Door time (us), by N (-2147483648 is 0N!)
@door_us[8]:
[32, 64)              24 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[64, 128)             3 |@@@@@@                                              |

@door_us[9]:
[64, 128)             26 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[128, 256)             1 |@@                                                  |


== Calls, total us and raises, by N and q function
@calls[9, .z.ts]: 27
@calls[8, .z.ts]: 27
@total_us[8, .z.ts]: 1404
@total_us[9, .z.ts]: 2629
```

- **`PID`** stands for the L process ID, hidden in this capture. `Attached 7 probes`: the door
  start and done probes, the function entry and return probes that name the caller, the 5 s
  interval, start and stop.
- **`SLOW DOOR`** (none here): a door call over 10000 us, printed as it finishes: `N`, us, your
  innermost q function, up to 47 bytes of the argument as text after `arg:`, and `(raised)` if it
  failed. The first 20 per 5 s, then `(+N more SLOW DOOR)`. Every call here took under 256 us.
- **`04:17:19  doors 48 (9/s)  3497 us`**: door calls finished in those 5 s, the rate (count / 5)
  and their total time; silent when no door runs. Six more calls (about 536 us) finished before
  the stop, in the tables only.
- **`== Door time (us), by N`**: one histogram per door, `-N!` shown as `N` and `0N!` as
  -2147483648. The number beside each bucket is its call count. `-8!`: 24 calls of 32 to 63 us,
  3 of 64 to 127. `-9!`: 26 of 64 to 127 us, 1 of 128 to 255.
- **`== Calls, total us and raises, by N and q function`**: the top 15 pairs of door and q
  function, the thread's innermost function of yours (up to 63 bytes; L's own are skipped;
  `(top level)` on main outside them, `(worker)` on a pool thread). All 54 calls came from
  `.z.ts`. `@total_us`: 1404 + 2629 = 4033 us, about 52 us a `-8!` and 97 us a `-9!`: with equal
  counts, turning the bytes back took about 1.9 times as long as making them.
- **`@raised`** prints every failing pair, and is absent here: no recorded door call raised. An
  error raised outside a door is not here (`errors` sees it).

Door 52 (the `.dbg.probe`, `.dbg.tick` and `.dbg.tock` marks) is left out; a `\l` calls `-1!` once a
line; a door running at attach is skipped. Doors nest (`-32!` runs `.Q.btoa`), and an outer door's
time includes any door it calls. Look closer at `SLOW DOOR` lines, a histogram moving right, a jump
in rate or `@total_us` for one pair, an unexpected `@raised`, or doors that should not be on a hot
path (`-1!` from repeated script loads, `0N!` debug output).

**Next.** In q, inspect the named function (`.z.ts` here): reuse serialized bytes to avoid
repeating `-8!`, or reuse the decoded value to avoid repeating `-9!`; load scripts once; remove
`0N!` from hot paths. `calls 10` compares the caller's self and inclusive time with its door time;
`cpu 10` shows which q functions use the CPU (it cannot see inside one door). A slow door that
blocks: `tsa 5`, then `off 10` or `locks 10`; file and `\l` doors `files`. A raise: `errors 10`
gives the error text, a q stack (possibly shortened) and the start of the evaluation. For longer,
cheaper runs, copy `recipes/bangs.bt` without the two `function__` probes and the q function key;
if you change `interval:s:5`, change its `/ 5` too.

**Cost:** high: `function__*` fires on every q lambda call to name the caller; keep runs short.

### `errors`

Which errors does L raise, trapped ones included, from which q stack and evaluation, and how
often? A handler (`@[f;x;h]`) can swallow hundreds of errors a second while the logs stay clean.

```sh
sudo ./ltrace 335800 errors 8
```

```text
ltrace: errors on L 335800 for 8s; Ctrl-C stops and prints
Attached 6 probes
04:21:25  ERR  'type  in {f each til 50  g each til 20};f;{x+`a}  eval: (tick)
04:21:25  ERR  'boom  in {f each til 50  g each til 20};g;{'boom}  eval: (tick)
04:21:30  errors 1750 (350/s)  latest 'boom

== Errors, by text and q stack
@errors[boom, {f each til 50  g each til 20};g;{'boom}]: 760
@errors[type, {f each til 50  g each til 20};f;{x+`a}]: 1900

== Errors, by text and eval
@errors_by_eval[boom, (tick)]: 760
@errors_by_eval[type, (tick)]: 1900
```

- **`ERR`** lines show each new pair of error text and q stack the first time it fires: the time,
  the error (up to 128 bytes; a re-raise fires again), the q stack after `in`, and after `eval:`
  up to 64 bytes of the innermost open evaluation on that thread. Repeats are still counted, and
  only the first 20 new pairs per 5 s get a line, then `(+N more ERR)`. Here `f` raises `'type`
  in ``{x+`a}`` and `g` signals `'boom`.
- **`eval:`** labels: `(tick)` is a `.z.ts` timer tick; `(no eval seen)` is the main thread before
  any evaluation, or in one begun before attach; `a pool thread` is a `-s N` worker.
- **`04:21:30  errors 1750 (350/s)  latest 'boom`**: in those 5 s L raised 1750 errors, 350 a
  second on average; `'boom` was the last, though `'type` was more frequent. The line is silent
  when nothing is raised. Another 910 came before the stop, in the tables only.
- **`== Errors, by text and q stack`**: the top 15 pairs for the run, text without its `'`:
  1900 + 760 = 2660.
- **`== Errors, by text and eval`**: the same 2660 raises, grouped by evaluation. All came from
  `(tick)`, the timer, not a client.
- A single `'q.q: No such file or directory` at startup is L's optional init file, handled.

Silence means L raised nothing while the tracer ran: run it while the symptom happens, and longer
for intermittent failures. The probe sees raises; it cannot tell whether a handler caught one.

**Next.** Inspect `f` and `g` and their handlers; where errors drive routine control flow, test the
input instead, then run `errors` again. For their time, `calls 10` (self and inclusive) or `cpu 10`.
Query text after `eval:`: `clients` finds busy connections and their slowest requests, `evals`
gives latency by kind and counts by handle; neither links an error to a client. For load and read failures
`files`, socket failures `ipc`, `-N!` failures `bangs`.

**Cost:** low to moderate: `error` fires only on a raise; `eval__start`/`eval__done` name the
evaluation.

### `heap`

Use `heap` when memory keeps climbing or L nears its workspace limit (`-w`): it shows how much
heap L takes from the system, how fast, in small chunks or large blocks, and which q functions and
evaluation were running. Reusing heap it already holds prints nothing. Captured on a `-s 4` server
whose 200 ms `.z.ts` appends 50,000 longs to a global `keep` and computes `sum keep*2`:

```sh
sudo ./ltrace 387018 heap 8
sudo ./ltrace 387018 heap 8 | ./ltrace svg > heap.svg   # the same, as a flame graph
```

```text
ltrace: heap on L 387018 for 8s; Ctrl-C stops and prints
Attached 6 probes
04:26:07  GROW  +    4096 KB  large  heap     14 MB  main    in { keep::keep,til 50000  s:sum keep*2  s }  [(tick)]
04:26:07  GROW  +    4096 KB  large  heap     18 MB  main    in { keep::keep,til 50000  s:sum keep*2  s }  [(tick)]
04:26:11  GROW  +    2048 KB  large  heap     20 MB  main    in { keep::keep,til 50000  s:sum keep*2  s }  [(tick)]
04:26:11  GROW  +    6144 KB  large  heap     26 MB  main    in { keep::keep,til 50000  s:sum keep*2  s }  [(tick)]
04:26:12  heap 26 MB  +16384 KB in 5s (3276 KB/s), 4 growths

== Heap grown (KB), session total, then by q stack, eval and kind
@total_kb: 16384
@grown_kb_by_qstack[{ keep::keep,til 50000  s:sum keep*2  s }]: 16384
@grown_kb_by_eval[tick]: 16384
@grown_kb_by_kind[large]: 16384

== folded KB total 16384: heap growth (KB), by q stack
16384 { keep::keep,til 50000  s:sum keep*2  s }
== end
```

- **`Attached 6 probes`**: start, stop, the 5 s interval, the heap-growth probe and the two
  evaluation probes that name the evaluation. The four `GROW` lines are four growths.
- **`GROW`**, one per growth (the first 20 per 5 s, then `(+N more GROW)`):
  - `+ 4096 KB`: bytes added, in whole KB; for a block that grew, only the increase. The four add
    up to 16384 KB.
  - `large`: a block from about 2 MB, mapped or regrown; `small`: a chunk taken for small
    allocations (it can itself pass 2 MB).
  - `heap 14 MB`: what L holds from the system after this growth, truncated. It is not RSS (the
    pages in RAM): new pages count in RSS only when touched, and RSS also holds code and mapped
    files.
  - `main` or `worker`: which thread grew it.
  - `in ...`: the q stack, here the timer function (its own `;` show as spaces, since `;` joins
    frames).
  - `[(tick)]`: up to 63 bytes of the innermost open evaluation on that thread. `(no eval seen)`:
    main with none open, or one begun before attach; `a pool thread` on a worker.
- **`04:26:12  heap 26 MB  +16384 KB in 5s (3276 KB/s), 4 growths`**: every 5 s with a growth.
  The heap held 26 MB at the last growth; L took 16 MB in the window (16384 / 5 KB/s). Frees are
  invisible, so the rate is gross growth. No growth followed, so the window equals the run.
- **`== Heap grown (KB), ...`**: the run's total, then the top 10 q stacks, the top 10
  evaluations, and the split by kind. `tick` in `@grown_kb_by_eval` is the timer shown as
  `[(tick)]` on the `GROW` lines: all 16 MB came from timer ticks, all of it `large`.
- **`== folded KB total 16384 ...`**: `16384 { ... }` gives all 16 MB to one path, so its box spans
  the whole flame graph ([Flame graphs](#flame-graphs)).

A burst of `GROW` lines at warm-up, then silence, is L taking memory once and reusing it. Steady
`GROW` lines and a positive rate interval after interval under steady load, when the same workload
normally goes quiet, point to growing retained data or larger temporaries. A large short-lived
vector can also grow the heap when it outgrows the free blocks L holds.

**Next.** All four growths happened in the timer function; the trace cannot tell the append from
the multiplication. Check the unbounded `keep` first (cap, trim or clear it), then try
`2*sum keep`, which does not build the doubled vector. Compare `.Q.w[]` before and after repeated
runs under the same load: `used` should level off and growth stop after warm-up. `.Q.gc[]` hands
cached blocks back to the system, which can itself cause later growth. Many q stacks: draw them
with `./ltrace svg`. Query text in brackets: `clients` shows each source's slowest request and
`evals` requests over 50 ms with their handles; neither links a growth to a client. Swap, or RSS
rising while `heap` is silent: `faults` (and `files` for mapped columns). Workers growing large
blocks together and stalling: `locks` (`mg` is the large-block cache lock) or `tsa`.

**Cost:** low to moderate: `heap__grow` is rare; `eval__start`/`eval__done` name the evaluation.

### `leak`

Use `leak` when a process holding L keeps more memory than its work explains: RSS or the count of
mappings grows across rounds that should return to the same place, or stays up after the work
(a client's `l_stop`) is done. `leak` pairs each large block L takes with the one that gives it
back, by address, and prints what is still held when the run stops or the traced process exits.
Its source is L's own `heap__grow` probe wherever the image carries it (the L server, `libembedl` and
`libl` from lv4-beta-20261220-1): a growth fires with the block's address, a return with negative bytes and the
same address. On an image without the probe (a `libl` before lv4-beta-20261220-1), `leak` falls back to uprobes
on libc's `mmap`, `munmap` and `mremap`, filtered to calls from L's image; the runs below are that
fallback. An L server or `libembedl` before lv4-beta-20261220-1 carries `heap__grow` with no address (its fifth
argument is always 0, and it never fires on a return), so `leak` stops at its first growth with
`this L's heap__grow carries no addr`: trace an lv4-beta-20261220-1 or later build. To tell beforehand, `readelf
-n` on the image: an lv4-beta-20261220-1 `heap__grow` note's fifth argument is a register (such as `-8@%rdx`), an older
one's the constant `-8@$0`. Captured on a Zen 5 host against a C client of
`libl` that makes 30 requests for `enlist 131072?100` (a 1 MiB reply) over one link, then stops
and exits; first on the parent of the client-block fix, then with it (`BUILD` stands for the
build directory; captured with 0.4.0, and 0.4.1 names the image as mapped,
`/proc/PID/map_files/START-END`, where these show its path):

```sh
sudo ./ltrace 188053 leak       # the client's PID; the run ends when it exits
```

```text
ltrace: leak on L 188053; Ctrl-C stops and prints
Attached 7 probes
leak: C sites are offsets into /proc/188053/root/BUILD/lib/libl.so.5.0.0

== Held at stop: L's large mappings taken during the trace and not returned
OUT      1024 KB  age    953 ms  tid 188053  +0x13e02  in [no frame root];;
OUT      1024 KB  age    953 ms  tid 188053  +0x13e02  in [no frame root];;
held 2 blocks, 2048 KB
```

With the fix, the same client:

```text
ltrace: leak on L 190490; Ctrl-C stops and prints
Attached 7 probes
leak: C sites are offsets into /proc/190490/root/BUILD/lib/libl.so.5.0.0

== Held at stop: L's large mappings taken during the trace and not returned
held 0 blocks, 0 KB
```

- **`Attached 7 probes`**: the start, the end, and five in libc held to this process (`-p`): the
  entry and return of `mmap` and `mremap`, and the entry of `munmap`. With the probe source it is
  `Attached 4 probes` (the start, the end, `heap__grow` twice), an `OUT` line's site is `+0x0` and
  its q stack the probe's (`client` in `libl`).
- **`OUT`**, one per block still mapped: its size, how long before the stop it was taken, the
  thread, the C site and the q stack. The site is the return address of L's `mmap` call as an
  offset into the image named on the `leak:` line: `addr2line -fe libl.so.5.0.0.twin 0x13e02`
  prints `m1_slow`, L's large-block allocator. `[no frame root]`: `libl` runs no q, so it has no q
  frames; in an L the q stack shows here.
- **`held`**: the count and total. Here the client had stopped and exited, yet two 1 MiB blocks
  were still mapped: the large-block cache kept a client's freed blocks for reuse with no client
  left to reuse them. On the fix, a client's block is cached only while a client is live, so the
  stop gives them back: `held 0 blocks`.

What it counts, and what it can miss:

- Only mappings of 1 MiB or more, private and anonymous, with no address hint: L's large blocks
  and the chunks it carves small blocks from.
- Only L's own calls: the `mmap` must return into L's image (the L binary, `libl.so` or
  `libembedl.so`), so a host program's own mappings never show. A mapping L makes through another
  library (a `malloc` large enough to be mapped) is not seen; nor is one taken before the attach.
- Held is not leaked: L keeps a block it may reuse, and the chunks for small blocks stay. Read the
  list after work that should have returned everything, and compare two rounds: a block a second
  round adds is the finding.
- A block given back in pieces is followed only by its head and by a trim of its tail right after
  it was taken. A tail trimmed later (as `mos_dd` trims the MOS reservation) shows its full size
  as held.
- One L image is traced: the L binary, else the first `libl.so*` or `libembedl.so*` in
  `/proc/PID/maps` that carries L's probes, opened as mapped (since 0.4.1: also a file deleted or
  replaced under its host). A second L image in the same process is not seen.
- The image's address range is found in `/proc/PID/maps` by the file's inode and the path maps
  shows, not by the device: under overlayfs, maps can name a different device than `stat`. When no
  range is found, `leak` refuses with `IMAGE: no range in its maps` rather than run, because an
  empty range would read as `held 0 blocks`. A library replaced on disk while the process ran (maps
  says `(deleted)`) is found since 0.4.1; 0.4.0 refused it so. Checked on a Zen 4 host (kernel 6.8)
  against a C client of `libl` before the block-cache fix: with the library under an overlayfs mount
  in its own mount namespace (`unshare -m`), maps and `stat` agreed (`00:a7b`), and both the old and
  new match found the two held 1024 KB blocks. With the library replaced on disk under the running
  client, the old device and inode match printed `held 0 blocks, 0 KB`, and 0.4.0 refused.

**Next.** A site in `m1_slow` held after a client's `l_stop`: that is L's block cache, and the fix
above. A site that grows per round in an L: `heap` for the q stack that grew it, then the q code.

**Cost:** low: one uprobe on each `mmap`, `munmap` and `mremap` the process makes, whatever the
size; the size and caller tests run in the kernel.

### `files`

Where do `\l` loads (a q script or a database directory) and file or column reads spend their
time, and which reads take over 5 ms? A read is `get`, a column's first open, `.d`,
`read0`/`read1`/`0:`/`1:`/`hcount`, a `-11!` replay (all of it) or a symbol domain. A mapped
column's read is its open, not its later page faults; a column already open, or a read naming no
file, fires nothing.

```sh
sudo ./ltrace PID files 8
```

```text
ltrace: files on L PID for 8s; Ctrl-C stops and prints
Attached 7 probes
04:19:29  LOAD  d1       0.1 ms incl       0.1 ms self  s.q
...
04:19:30  LOAD  d1       0.0 ms incl       0.0 ms self  s.q
...
04:19:33  LOAD  d1       0.1 ms incl       0.1 ms self  s.q
04:19:34  reads 48 (9/s)  33423 us
  (+4 more LOAD/READ)
04:19:34  LOAD  d1       0.1 ms incl       0.1 ms self  s.q
...
04:19:35  LOAD  d1       0.2 ms incl       0.2 ms self  s.q
...

== Loads, by self us (nested loads taken out), then inclusive us
@load_self_us[s.q]: 4408
@load_incl_us[s.q]: 4408

== Read latency (us, outermost reads)
@read_us:
[8, 16)               20 |@@@@@@@@@@@@@@@@@@@@@@@@@@@                         |
[16, 32)              16 |@@@@@@@@@@@@@@@@@@@@@                               |
[32, 64)               2 |@@                                                  |
[64, 128)              0 |                                                    |
[128, 256)             0 |                                                    |
[256, 512)             0 |                                                    |
[512, 1K)              0 |                                                    |
[1K, 2K)              38 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|


== Reads, by total us, count and q stack
@read_us_by_path[s.q]: 701
@read_us_by_path[big]: 51707
@reads[s.q]: 38
@reads[big]: 38
@reads_by_qstack[{v:read1 `:big  system "l s.q"  s:sum v  s}]: 76

== folded ns total 52408324: read ns (outermost reads), by q stack
52408324 {v:read1 `:big  system "l s.q"  s:sum v  s}
== end
```

- **`LOAD`**: one line per `\l`: time, depth (`d1` top level, `d2` a `\l` inside another),
  inclusive ms (nested loads included), self ms (nested loads taken out), the path (128 bytes),
  and `(raised)` if it failed. Times are truncated to 0.1 ms, so `0.0` is under 0.1 ms.
- **`READ`** (none here): a read over 5 ms, as `time  READ  ms  path  in q stack`. The histogram
  shows all 76 reads under 2.048 ms. Loads and slow reads share the 20-line cap, so a missing
  `READ` line proves little once the cap is hit.
- **`04:19:34  reads 48 (9/s)  33423 us`**: outermost reads in the 5 s (a read inside a read, a
  column's `#` companion or a symbol domain, counts once): 48 reads, 33.4 ms. The other 28 reads,
  about 19 ms, came before the stop and are in the tables only.
- **`(+4 more LOAD/READ)`**: 24 loads in that window, 20 printed. Hidden ones are still counted.
- **`== Loads`**: the top ten paths by self and inclusive us: 38 loads of `s.q`, 4408 us both
  ways, so no nested `\l`. A large gap between the two means time went to child `\l` files.
  Failed loads are listed as `@load_failed` (absent here).
- **`== Read latency`**: outermost reads only, in two groups: 38 in `[8, 64)` us (`s.q`) and 38 in
  `[1K, 2K)` (`big`).
- **`== Reads`**: every read, nested ones included: total us and count by path, and the top ten q
  stacks by count. One function made all 76, split evenly between `read1` of `big` (51707 us) and
  the script load (701 us). Failed reads are listed as `@read_failed` (absent here).
- **`== folded`**: outermost read ns by q stack, for `./ltrace svg`: 52408324 ns, 52.4 ms, the same
  as 701 + 51707 us.

The path tables count nested reads; the histogram, the 5 s line and the folded section count only
outermost ones, so in other runs their totals can differ.

**Next.** Here one function reads `big` and reloads `s.q` 38 times: check whether either changes
between calls; if not, load it once and reuse it. For a slow `READ`, its q stack names the caller;
`evals` shows evaluations over 50 ms around then, and `off` where in the kernel the read blocks.
A slow `\l`: if inclusive is far above self, find the slow `d2` path; if self is high, `calls` or
`cpu`. Opens fast but queries on mapped columns slow: `faults` (L reads ahead when it maps a
column, so a cold one may fault little: check `cpu` too) and `decodes`. For `(raised)` or a
failure table, `errors`.

**Cost:** low: fires only on `\l` loads and file or column reads.

### `decodes`

Which encodings does L decode, and where does it decode whole columns? Data in L stays compressed,
and most operations run on the codes. When one cannot, L decodes a *window* (a range of a column's
lanes) or the whole column into plain values. Use it when queries on compressed columns are slow
or take unexpected CPU or memory, or when `top` reports decodes. Captured on a server whose 200 ms
timer calls `bill col`, where `col` is a compressed million-lane symbol column and
`bill:{count -8!x}`:

```sh
sudo ./ltrace 527960 decodes 6
```

```text
ltrace: decodes on L 527960 for 6s; Ctrl-C stops and prints
Attached 6 probes
04:52:29  WHOLE  sym:dict:2b  1000000 lanes  589 us  main  in {bill col  n::n+1  if[n>=12  system "t 0"]};bill  eval: (tick)
04:52:29  WHOLE  sym:dict:2b  1000000 lanes  434 us  main  in {bill col  n::n+1  if[n>=12  system "t 0"]};bill  eval: (tick)
04:52:29  WHOLE  sym:dict:2b  1000000 lanes  615 us  main  in {bill col  n::n+1  if[n>=12  system "t 0"]};bill  eval: (tick)
04:52:30  WHOLE  sym:dict:2b  1000000 lanes  494 us  main  in {bill col  n::n+1  if[n>=12  system "t 0"]};bill  eval: (tick)
04:52:30  WHOLE  sym:dict:2b  1000000 lanes  444 us  main  in {bill col  n::n+1  if[n>=12  system "t 0"]};bill  eval: (tick)
04:52:30  WHOLE  sym:dict:2b  1000000 lanes  436 us  main  in {bill col  n::n+1  if[n>=12  system "t 0"]};bill  eval: (tick)
04:52:34  decodes 6  whole 6  lanes 6000000

== Decode time (us), by codec
@decode_us[sym:dict:2b]:
[256, 512)             4 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[512, 1K)              2 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|


== Lanes decoded, by codec
@lanes[sym:dict:2b]: 6000000

== Whole columns, by codec, q stack, eval
@whole[sym:dict:2b, {bill col  n::n+1  if[n>=12  system "t 0"]};bill, (tick)]: 6

== folded ns total 3014660: whole-column decode ns, by codec and q stack
3014660 sym:dict:2b;{bill col  n::n+1  if[n>=12  system "t 0"]};bill
== end
```

The probe fires for every requested decode, also when the decoder declines a window: there is no
success flag, so every count and lane total here is an upper bound. One begun before attach is
skipped; an operation that stays on the codes fires nothing.

- **`Attached 6 probes`**: start, stop, the 5 s interval, the decode probe and the two evaluation
  probes that name the evaluation.
- **`WHOLE`**: a decode of every lane of a column of 1000 lanes or more (smaller ones count only
  in the summary and tables). The first 20 per 5 s, then `(+N more WHOLE)`. After the time:
  - the codec, `family:layout[:mode][:width]b`: `sym:dict:2b` is a symbol column held as 2-bit
    dictionary codes (others read like `num:packed:frame:8b` or `num:affine`);
  - the column's lanes and the decode's time in us;
  - `main` or `worker` (a `-s N` pool thread);
  - `in`, the q stack: the timer function called `bill`, which decoded;
  - `eval:`, up to 60 bytes of the innermost open evaluation on main (a worker shows main's).
    `(no evaluation)` means the tracer has none recorded; it may have begun before attach.
- **`04:52:34  decodes 6  whole 6  lanes 6000000`**: every 5 s with a decode: all decode events
  (windows and whole columns), whole columns of 1000 lanes or more, and the requested lanes summed
  (6 x 1,000,000). `lanes / decodes` is the average window. The last, partial interval prints no
  line, but the tables also total six, so it added none.
- **`@decode_us`**: every decode's time by codec: 4 from 256 to 511 us, 2 from 512 to 1023. Read
  the counts: here the bar for 2 is longer than the bar for 4.
- **`@lanes`**: requested lanes for the run, every decode, by codec.
- **`@whole`**: the top 20 by codec, q stack and evaluation: six million-lane `WHOLE` events in
  `bill`, all during timer evaluations. The probe names no column, so the trace cannot say
  whether it was the same column each time.
- **`== folded ns total 3014660 ...`**: each row is ns, then `codec;q stack`. The one path ending
  in `bill` holds all 3,014,660 ns (3.01 ms; the six truncated `WHOLE` times sum to 3012 us).
  `== end` marks a complete section.

Windows are normal: an algorithm on the codes reads a slice by design. A low `whole` can also mean
large partial windows, or whole columns under 1000 lanes. Look closer at repeated `WHOLE` decodes
of large columns from a frequently called q function, at `(+N more WHOLE)`, or at a jump in
`whole`, `@lanes` or the upper `@decode_us` buckets.

**Next.** Inspect the innermost function after `in` (`bill`) and the evaluation for what forces the
full decode: here `-8!` serializing the whole column; elsewhere, often a whole column handed to an
operation that needs plain values. Filter or aggregate first, so L decodes only the rows it needs
or stays on the codes, and do not decode an unchanged column on every tick; then run `decodes`
again and compare `whole` and `@lanes`. Many codecs and q stacks: `./ltrace svg`. Slow driving
evaluations or busy sources: `evals`, `clients`. The function's inclusive time: `calls`; where the
CPU goes: `cpu`. Memory: `heap`, `faults`. `worker` lines: `pool`. Slow while `decodes` is
silent: `tsa`.

**Cost:** high on compressed data: `decode__done` fires per window; time-box it.

### `pool`

Is the `-s N` worker pool busy, idle or skewed across slots? A parallel operation runs as a *wave*
of *chunks* (tasks), one per slot. The main thread runs slot 0, then at the join runs any worker
chunk no worker has claimed yet (it keeps that chunk's slot), then waits.

```sh
sudo ./ltrace 340483 pool 6
```

```text
ltrace: pool on L 340483 for 6s; Ctrl-C stops and prints
Attached 4 probes
04:20:48  pool  4 slots  65 tasks (13/s)  busy 83.9%  task max 282646 us  skew 1.0x

span 5265403 us (first task start to last task done)  pool busy 93.2% of 4 slots
chunks of slots 1+ run by main: 0

== Per slot: tasks, busy us, lanes
@tasks[2]: 19
@tasks[3]: 19
@tasks[1]: 19
@tasks[0]: 19
@busy_us[0]: 4845719
@busy_us[2]: 4867896
@busy_us[3]: 4944246
@busy_us[1]: 4980411
@lanes[2]: 0
@lanes[1]: 0
@lanes[0]: 0
@lanes[3]: 608

== Task time (us)
@task_us:
[128K, 256K)          43 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[256K, 512K)          33 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@             |
```

- **The 5 s line**, printed only while chunks finish. Silence does not mean idle: a wave L runs
  serially (one chunk, a `peach` inside a `peach`, `-s 1`) fires nothing.
  - `4 slots`: the highest slot seen this session + 1, so a later narrow wave does not make the
    pool look smaller. Fewer than `-s N` means waves too narrow to use it all.
  - `65 tasks (13/s)`: chunks finished in the 5 s; 11 more finished before the stop, 76 in all.
  - `busy 83.9%`: their elapsed time over 5 s x 4 slots. That includes time a chunk spent blocked
    or waiting for a CPU, which `tsa` separates. A chunk counts whole in the interval it ends in,
    so `busy` can pass 100%.
  - `task max 282646 us`: the slowest chunk in the 5 s, about 283 ms.
  - `skew 1.0x`: the busiest slot over the mean slot, truncated to 0.1 and shown no lower than
    1.0x. Threads race on the busiest value, so skew can read low; a narrow wave can read high
    even when its chunks are even.
- **`span ... pool busy 93.2% of 4 slots`**: all chunk time over the span from the first chunk's
  start to the last one's end (5.27 s; racing threads can make it a little short), times the
  slots. It differs from 83.9% because it covers 11 more chunks and a different time span.
- **`chunks of slots 1+ run by main: 0`**: worker chunks the main thread ran itself. A high count
  means workers often had not claimed their chunks when main finished its own: check `tsa` for
  `runq`.
- **`== Per slot`** (session totals): `@tasks` 19 on each slot; `@busy_us` 4.85 to 4.98 s, within
  3% of each other. `@lanes` sums the ranges dealt to each slot, but `peach` deals its items from
  one shared cursor, so `608` on slot 3 does not mean slot 3 did all 608 items: slots 0 to 2 each
  finished 19 chunks with zero lanes.
- **`== Task time (us)`**: 43 chunks took 131 to 262 ms and 33 took 262 to 524 ms. A pile-up in
  microsecond buckets means dispatch may cost as much as the work: compare with a serial run.

**Next.** `cpu` shows where the CPU goes; `calls` finds q functions with high elapsed time or slow
single calls. High skew or a long tail: `calls` for the slow function, and split uneven inputs so
no single item dominates a `peach`. Low `busy`, or silence while L is slow: `tsa`, then the
recipe it names; remove a nested `peach` (it runs serially). Many tiny chunks: give each `peach`
item more work.

**Cost:** high under parallel load: `task__done` fires once per chunk.

### `locks`

Which of L's internal locks do threads wait on, for how long, and from which q stack? Use it when
`-s N` work scales poorly or stalls, or when `tsa` or `top` shows lock time
([the walk-through](#a-walk-through-the-half-second-timer)). The probe fires only on a *contended*
wait, when a thread finds a lock already held ([lock names](#recipes)). Captured on a `-s 4` server
whose 500 ms `.z.ts` makes 80,000 new symbols a tick in four `peach` chunks:

```sh
sudo ./ltrace PID locks 8
```

```text
ltrace: locks on L PID for 8s; Ctrl-C stops and prints
Attached 5 probes
04:52:48  lock waits 5706 (1141/s)  67477 us waited

== Wait (us), by lock
@wait_us[sym]:
[0]                 5244 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[1]                   55 |                                                    |
[2, 4)                13 |                                                    |
[4, 8)                 6 |                                                    |
[8, 16)                0 |                                                    |
[16, 32)               0 |                                                    |
[32, 64)             670 |@@@@@@                                              |
[64, 128)            282 |@@                                                  |
[128, 256)            87 |                                                    |
[256, 512)             6 |                                                    |
[512, 1K)              1 |                                                    |


== Waits and total us, by lock and q stack
@waits[sym, {k+::1  raze mk peach n+20000*til 4  n+::80000  if[k>=12  syste;{`$"sym",/:string x+til 20000}]: 1562
@waits[sym, {`$"sym",/:string x+til 20000}]: 4802
@wait_total_us[sym, {k+::1  raze mk peach n+20000*til 4  n+::80000  if[k>=12  syste;{`$"sym",/:string x+til 20000}]: 20649
@wait_total_us[sym, {`$"sym",/:string x+til 20000}]: 52816

== Still waiting at stop (thread id, lock)

== folded ns total 73465910: lock wait ns, by lock and q stack
20649107 sym;{k+::1  raze mk peach n+20000*til 4  n+::80000  if[k>=12  syste;{`$"sym",/:string x+til 20000}
52816803 sym;{`$"sym",/:string x+til 20000}
== end
```

- **`PID`** stands for the L process ID, hidden in this capture. `Attached 5 probes`: the two lock
  probes, the 5 s interval, start and stop (not five locks).
- **`LONG WAIT`** (none here): when a thread gets the lock after more than 10000 us (truncated to
  whole us), the time, the lock, the us and the q stack. The first 20 per 5 s, then
  `(+N more LONG WAIT)`. The longest wait here was 512 to 1023 us.
- **`04:52:48  lock waits 5706 (1141/s)  67477 us waited`**: waits that *completed* in those 5 s,
  the rate (count / 5) and the time waited, summed over threads. No line means no wait completed;
  a thread still stuck shows under `Still waiting at stop`. The tables cover the run, 6364 waits
  and 73465 us, so 658 waits (about 6 ms) came after this line.
- **`@wait_us[sym]`**: one histogram per contended lock, each wait truncated to us (`[0]` is under
  1 us). Only `sym` waited: 5318 waits under 8 us (5244 under 1), none from 8 to 31, and 1046 from
  32 to 1023 us. Those 1046 are 16.4% of the waits but over 92% of the time waited.
- **`@waits`, `@wait_total_us`**: the top 15 lock and q stack pairs by count and by total us. A
  frame's text is cut at 63 bytes (`syste`). Both stacks wait on `sym` in
  ``{`$"sym",/:string x+til 20000}``, the function making the symbols:
  - with the timer frame first, main running its own `peach` chunk: 1562 waits, 20649 us;
  - without it, consistent with the workers: 4802 waits, 52816 us. The tables carry no thread IDs.
  Wait time sums over threads, so under heavy contention it can pass wall-clock time.
- **`== Still waiting at stop`**: threads (OS thread ID and lock) that had not yet got their lock
  at the stop; empty here. The same thread and lock run after run: a long holder or a stuck thread.
- **`== folded ns total 73465910 ...`**: rows of `<ns> <lock>;<q stack>`: 20649107 ns (28.1%) and
  52816803 ns (71.9%). They sum to the separately counted total, so the rows account for all the
  recorded wait time.

Look closer when the rate or the time waited climbs above a normal day, when the histogram moves
into millisecond buckets (`[1K, 2K)` and up), when `LONG WAIT` lines line up with slow queries,
or when one lock and q stack comes to dominate.

**Next.** For `sym`, as here: make the symbols once before `peach` runs, or keep values with many
distinct entries as strings, then run `locks` and `tsa` again under the same load. For `mg`, cut
large temporary allocations per chunk (`heap`); for `mx`, `mc`, `sd`, `et`, `fkp`, `frp` or `fcw`,
look in `files` for repeated loads or opens; for `x4pc`, `decodes`. `tsa` shows the share of
`lock` per thread and per slow evaluation; `off` the kernel blocking paths (a worker blocked on a
lock L does not probe reads as idle); `pool` compares chunk times and balance across slots;
`evals` or `calls` whether the waiting q code slows queries. Many stacks at once:
`./ltrace svg > locks.svg`.

**Cost:** fires only on a contended wait; cost grows with contention.

### `ipc`

Which of L's sockets move bytes, fill their send buffer, close or fail? It traces the socket
system calls (send, receive, and failed `accept4`, `connect`, `socket`, and an `openat` out of
descriptors); it sees neither RDMA rings nor L's in-process async send backlog. On an L with the
conn probes it names, at stop, each link's peer by handle, and the shm and rdma links whose bytes
no socket carries.

```sh
sudo ./ltrace 367658 ipc 8
```

```text
ltrace: ipc on L 367658 for 8s; Ctrl-C stops and prints
Attached 15 probes
04:24:19  tx 0 KB  rx 0 KB  calls 377  tx full 0 (rx empty 0)  EOF 0  errors 0

== Bytes and calls, by handle (fd) and direction
@bytes[5, rx]: 287
@bytes[5, tx]: 310
@calls[5, rx]: 287
@calls[5, tx]: 310

== Message bytes, by direction
@msg_bytes[rx]:
[1]                  287 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|

@msg_bytes[tx]:
[1]                  310 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|


== EAGAIN (tx: buffer full; rx: nothing yet), EOFs and errors (by errno), by handle

== Failed descriptor calls, by call and errno
```

- **The 5 s line**, printed while there is a socket call or an error:
  - `tx`, `rx`: KB L sent and received in the 5 s, truncated (`0 KB`: these calls moved one byte
    each).
  - `calls`: send and receive calls, failures included.
  - `tx full`: sends that got `EAGAIN` (errno 11): the send buffer was full and the send would
    have blocked.
  - `rx empty`: receives with nothing to read yet; normal on a non-blocking socket, so counted
    apart.
  - `EOF` (end of file): receives that returned 0 bytes: on a stream socket, the peer finished
    sending.
  - `errors`: other send or receive failures, failed `accept4`, `connect` and `socket` (11 and
    115 `EINPROGRESS`, a non-blocking call that goes on, aside), and `openat` out of descriptors.
- This line covers 377 calls; the tables cover all 597 (287 receives + 310 sends), 220 of them
  after it.
- **`== Bytes and calls`**: the top 20 (handle, direction) pairs. The handle is the fd: the number
  `.z.w`, `clients` and `evals` show. Handle 5 moved one byte per call.
- **`== Message bytes`**: bytes per successful call, as a power-of-two histogram. A call is not a
  message: TCP can split one message across calls or join several in one. Every call here moved
  one byte, as when two L on the same host pass payloads through a shared-memory ring and use the
  socket only to say data is ready. To send the payloads over the socket, start both ends with
  `L_RING=0 L_UDS=0 L_NT=0`.
- **`== EAGAIN ..., EOFs and errors`**: by handle: `EAGAIN` as `[fd, dir]`, EOFs as `[fd]`, errors
  as `[fd, dir, errno]`. Empty: none.
- **`== Failed descriptor calls`**: by call and errno: `111` `ECONNREFUSED` (a refused connection;
  on the same host L tries a local socket before TCP, so it may not be a failed `hopen`: `errors`
  shows `'hopen_fail` when it is), `24` `EMFILE` (L is out of descriptors), `23` `ENFILE` (the
  host is). Empty: none.

- **`== Links, by handle (fd)`**, on an L with the conn probes only: each link seen during the run,
  its handle, peer, transport, `open` or `closed`, and the socket bytes it moved, counted per link
  (a link that reuses a handle number starts from 0); a `shm` or `rdma` link says its frames pass
  where this recipe cannot see, instead of showing it idle. A link's bytes are those moved while
  it was open (for a `shm` or `rdma` link, its socket's wakeups); the rest go to an unnamed `?` row
  of that handle, one for each stretch between
  links: a login's own handshake before its open, an HTTP request, a refused login. A link opened
  before the attach names, at its close, the row that collected its bytes, and the handle moves on
  to a fresh `?` row.
  The by-handle tables above stay per fd number. From
  [examples/11_conns](examples/11_conns/NOTE.md) (a busy tcp client `h7`, shm links with their
  sockets' wakeup bytes, a dialler's links and one-shots, each login before its open on a `?` row,
  `h6`'s uds link opened before the attach with only its own `rx 1920 B`, and `h5`'s `?` row: a tcp
  link opened before the attach and still open at the stop; per handle the rows add up to `@bytes`):

```text
== Links, by handle (fd): peer, transport, state, socket bytes seen
  h7     127.0.0.1:47516        tcp  closed  tx 529440 B  rx 3309000 B
  h9     127.0.0.1:47524        tcp  closed  tx 48 B  rx 264 B
  h13    127.0.0.1:47536        tcp  closed  tx 16 B  rx 88 B
  h8     unix:2812030           shm  closed  tx 16479 B  rx 16545 B  (wakeups: frames pass a shared memory ring, payload not seen)
  h12    unix:2812031           uds  closed  tx 16 B  rx 88 B
  h13    unix:2812031           uds  closed  tx 16 B  rx 88 B
  h12    127.0.0.1:47530        tcp  closed  tx 16 B  rx 88 B
  h9     unix:2812032           shm  closed  tx 1 B  rx 1 B  (wakeups: frames pass a shared memory ring, payload not seen)
  h12    127.0.0.1:47556        tcp  closed  tx 16 B  rx 88 B
  h12    127.0.0.1:47566        tcp  closed  tx 16 B  rx 88 B
  h10    unix:2812031           uds  closed  tx 48 B  rx 264 B
  h12    127.0.0.1:47550        tcp  closed  tx 16 B  rx 88 B
  h6     unix:2811907           uds  closed  tx 320 B  rx 1920 B
  h12    unix:2812031           uds  closed  tx 16 B  rx 88 B
  h11    unix:2812031           shm  closed  tx 3 B  rx 3 B  (wakeups: frames pass a shared memory ring, payload not seen)
  h12    ?                      ?    ?       tx 25 B  rx 32 B
  h10    ?                      ?    ?       tx 25 B  rx 32 B
  h5     ?                      ?    ?       tx 800 B  rx 4400 B
  h12    ?                      ?    ?       tx 25 B  rx 32 B
  h12    ?                      ?    ?       tx 25 B  rx 32 B
  h9     ?                      ?    ?       tx 25 B  rx 33 B
  h12    ?                      ?    ?       tx 25 B  rx 32 B
  h11    ?                      ?    ?       tx 25 B  rx 33 B
  h9     ?                      ?    ?       tx 25 B  rx 32 B
  h12    ?                      ?    ?       tx 25 B  rx 32 B
  h12    ?                      ?    ?       tx 25 B  rx 32 B
  h13    ?                      ?    ?       tx 25 B  rx 32 B
  h7     ?                      ?    ?       tx 25 B  rx 32 B
  h13    ?                      ?    ?       tx 25 B  rx 32 B
  h8     ?                      ?    ?       tx 25 B  rx 33 B
```

**Next.** A handle with the traffic or the `tx full`: find `h5` in `clients` (load and a sample
query) and `evals` (queries over 50 ms); a handle number can be reused after a disconnect.
Persistent `tx full`: check whether the peer reads slowly or the network is congested before
changing reply sizes. Unexpected EOFs or errors: `errors`, and `.z.pc`. For `24`, compare L's open
files with its limit (`/proc/PID/limits`); for `23`, the host's use in `/proc/sys/fs/file-nr`.
`tsa` shows `poll` inside an evaluation: `off`.

**Cost:** moderate, host-wide: about 50 ns on every system call of the host, about 0.25 us a send
or receive.

### `faults`

Which q functions fault memory pages in, and do any of those faults wait for the disk? A *page
fault* pauses a thread the first time it touches a page: new memory (a growing vector) or a page
of a mapped column. A *minor* fault is served from RAM; a *major* one waits for the disk (swap, or
a mapped page not in memory). L reads a column ahead when it maps it, so a cold column seldom
faults major: its read shows as CPU time (`tsa` `run`, `cpu`).

Captured on a `-s 4` server whose `.z.ts` timer runs every 200 ms, appending 200,000 random longs
to a global `G` and reading a 12 MB column file with `get`:

```sh
sudo ./ltrace PID faults 8
```

```text
ltrace: faults on L 361529 for 8s; Ctrl-C stops and prints
Attached 5 probes
04:23:42  faults 40/s  major 0/s

== Major faults (each also in the graph), by thread and innermost q frames
  
== folded faults total 300: page faults (1 in 100 sampled, x100), by thread, q frames
200 main{G::G,200000?1000000; d:get `:col; t:sum d}
100 pool(worker)
== end
```

- **`04:23:42  faults 40/s  major 0/s`**, printed every 5 s with a fault: `faults` is estimated,
  1 in 100 host faults sampled and counted 100 each (samples x 100 / 5), so each sample adds
  20/s and `40/s` is two samples. `major` is exact, the count / 5 truncated, so 1 to 4 majors
  read `0/s` but still appear in the table.
- **`== Major faults`**: every major fault, counted exactly, by thread and up to three innermost
  q frames. Empty: no major fault in this run; the output cannot tell whether the column was
  already cached or read ahead.
- **`== folded faults`**: the estimate of all faults, majors included, by thread and q frames.
  Only the sampler draws it, so the heading's "each also in the graph" holds for sampled majors;
  the table above counts the ones the sampler missed too.
  - `total 300`: three samples, two in the 5 s line and one after it. The rows sum to it.
  - `200 main{G::G,...}`: two samples on the main thread inside the timer's function; the trace
    cannot tell the append from the `get` or the `sum`.
  - `100 pool(worker)`: one sample on a worker with no q function of its own on its stack: a
    parallel chunk, or its spin before it parks.
  - Each row is a count, the thread, and its q frames, innermost first; `./ltrace fold` shows the
    boundaries and `./ltrace svg` draws it.

**Next.** Majors non-zero: check host memory and swap first, `off` for the time blocked in `fault`,
`heap` if growth pushes L into swap. A high minor rate: `heap` shows whether the same q functions
grow the heap (it reports memory taken from the system and is silent while L reuses its own).
Slow queries on mapped columns: `files` (it times opening a column, not later disk access),
`decodes`, `cpu`. `tsa` shows `fault` but `faults` little: that class also holds waits on the
memory-map lock; `off` shows them. Few hundred in total: run a minute or two.

**Cost:** low to moderate: 1 in 100 host faults sampled, and every major fault.

### `tsa`

Start with `tsa` (thread state analysis) when L is slow or unevenly loaded: it shows how each
thread spends its time and suggests what to run next. Each time a thread leaves a CPU, `tsa` splits
the gap until it returns into time in the run queue (the kernel's own count, so no wakeup is
traced) and time blocked, classed by what the thread was doing when it left: an L lock wait, the
system call in flight, or the task state.

```sh
sudo ./ltrace 397132 tsa 8
```

```text
ltrace: tsa on L 397132 for 8s; Ctrl-C stops and prints
Attached 12 probes
04:27:34  SLOW 78 ms: run 99%  do[10; f[]]
04:27:34  SLOW 102 ms: run 99%  do[10; f[]]
04:27:34  SLOW 91 ms: run 99%  do[10; f[]]
04:27:35  SLOW 89 ms: run 100%  do[10; f[]]
...
04:27:39  %          run runq idle lock poll file fault child sleep other
  main         29    0   70    0    0    0    0    0    0    0
  pool ( 3)    30    0   69    0    0    0    0    0    0    0
04:27:39  SLOW 84 ms: run 99%  do[10; f[]]
...
04:27:42  SLOW 76 ms: run 100%  do[10; f[]]

== Per thread: ms seen, then % per class; open ms: off CPU at stop
  tid      role       ms   run runq idle lock poll file fault child sleep other  open
  397134   pool     8145    37    0   59    0    0    0    0    0    0    2     0
  397132   main     8275    36    0   60    0    0    0    0    0    0    2     0
  397135   pool     8142    37    0   59    0    0    0    0    0    0    2     0
  397136   pool     8073    36    0   60    0    0    0    0    0    0    2     0

== Run-queue wait (us)
@runq_us:
[4, 8)                 1 |                                                    |
[8, 16)               19 |@@@@@@@@@@@@@@@@@                                   |
[16, 32)              44 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@            |
[32, 64)              29 |@@@@@@@@@@@@@@@@@@@@@@@@@@                          |
[64, 128)             37 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@                   |
[128, 256)            57 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[256, 512)            26 |@@@@@@@@@@@@@@@@@@@@@@@                             |
[512, 1K)             13 |@@@@@@@@@@@                                         |
[1K, 2K)              16 |@@@@@@@@@@@@@@                                      |
[2K, 4K)              10 |@@@@@@@@@                                           |
[4K, 8K)               1 |                                                    |


largest (idle aside): run; next: cpu: what runs
```

- **`SLOW`**: one line per top-level evaluation over 50 ms on the main thread, its wall time split
  by class: classes of 1% or more, truncated (so they can sum to 99%), then up to 60 bytes of its
  text. The first 20 per 5 s, then `(+N more SLOW)`. The ones shown spent 99 to 100% running;
  `do[10; f[]]` runs `f[]` ten times. `run` includes kernel time and spinning: `cpu` says where it
  goes.
- **The 5 s rows**: the header prints every 5 s even when L is idle; a row prints for a role with
  time seen. `pool ( 3)` is the number of worker threads seen switching. In this interval main ran
  29% of its time and the three workers together 30%. A thread still on a CPU has its run so far
  counted.
- **`== Per thread`**: the whole run, one row per thread that switched at least once (one that
  never switched is absent; `cpu` sees it). `ms` is the time recorded for the thread; a gap already
  open at attach is skipped, and one still open at stop is not in `ms` but in `open`. All four
  threads ran 36 to 37% and idled 59 to 60%; the 2% `other` is time the recipe does not class
  further.
- **`== Run-queue wait (us)`**: every run-queue wait, all threads: 253 waits, 27 of them 1 ms or
  longer. `runq` still reads 0 because each thread spent under 1% of its time queued; compare the
  waits with your latency budget.
- **`largest (idle aside)`**: the class with the most time across all threads, idle aside (idle
  only when nothing else was seen, so parked workers do not hide main's lock wait), and the recipe
  to run next. Read the `SLOW` lines first: one slow evaluation can be mostly `lock` while `run`
  is largest over the run, as in [the walk-through](#a-walk-through-the-half-second-timer).

The classes, and what to run next:

| class | meaning | next |
|---|---|---|
| `run` | on a CPU (a worker's spin before it parks counts here; its yields there are idle) | `cpu`; `calls` for elapsed time per function |
| `runq` | ready to run, waiting in the run queue for a CPU | host CPU contention or a *cgroup* (Linux resource group) CPU limit |
| `idle` | a parked worker, a worker's yield in its spin, main waiting for a client with no eval open, a console read | the client load: `clients` |
| `lock` | an L lock wait, or another futex wait (a worker parks the way a C library mutex waits, so a worker blocked on a mutex that is not one of L's probed locks reads as idle) | `locks`, then `off` |
| `poll` | a socket call, or select/poll inside an eval (a client's reply, a `system` command's pipe) | `ipc` and `clients`, or `off` |
| `file` | read, write, open, fsync | `files`, then `off` |
| `fault` | blocked in no system call: a page fault, or the memory map's lock (another thread's `mmap`, `mprotect` or `brk`; a probe's own trap takes it too, so under a high probe rate part of it is the tracer's: `off` shows that under `uprobe_notify_resume`) | `faults`, then `off` |
| `child` | waiting for a child process (`wait4`) | `off`: the q path blocked in `wait4` |
| `sleep` | `nanosleep` | match `sleep` on a `SLOW` line with `evals` |
| `other` | the rest, including a stopped or traced thread | `off` |

Idle is inferred from the call and the thread: the kernel cannot tell idle from waiting. An
evaluation begun before the tracer attached is not seen open. A sustained class is where to look,
not a verdict: `runq` may be contention or a limit, `file` a slow file or a large one.

**Cost:** moderate, host-wide: 0.2 us a system call and 0.35 us a context switch, any process.

### `cpu`

Which q functions use the CPU, how busy are main and the pool each second, and how much of it is
in the kernel? Every CPU is sampled 99 times a second; a sample that stops an L thread records its
q frames and kernel stack, so each is about 10.1 ms of one thread's CPU. It sees a busy thread that
never switches, which `tsa` misses.

```sh
sudo ./ltrace 373256 cpu 8
sudo ./ltrace 373256 cpu 8 | ./ltrace svg > cpu.svg     # the same, as a flame graph
```

```text
ltrace: cpu on L 373256 for 8s; Ctrl-C stops and prints
Attached 4 probes
04:24:39  main  17%  pool   55% (3 thr)  kernel   1%  samples 72
04:24:40  main  16%  pool   48% (3 thr)  kernel   1%  samples 64
04:24:41  main  16%  pool   51% (3 thr)  kernel   1%  samples 67
04:24:42  main  16%  pool   47% (3 thr)  kernel   2%  samples 63
04:24:43  main  16%  pool   51% (3 thr)  kernel   1%  samples 67
04:24:44  main  15%  pool   49% (3 thr)  kernel   1%  samples 64
04:24:45  main  15%  pool   46% (3 thr)  kernel   1%  samples 61

== Samples at 99 Hz, by thread (kernel: of those, in the kernel)
@thr[373266]: 112
@thr[373256]: 114
@thr[373267]: 122
@thr[373268]: 122
@thk[373266]: 3
@thk[373256]: 5

== folded samples total 470: on-CPU samples at 99 Hz, by thread, q frames, kernel
107 main
{ sum sqrt 1+til x }k){x'y}{ r:sum f 200000; r+:sum f each 2000#50000; r }
5 main
        _raw_spin_unlock_irqrestore+33
        try_to_wake_up+283
        wake_up_q+80
        futex_wake+359
        do_futex+398
        __x64_sys_futex+298
        x64_sys_call+273
        do_syscall_64+135
        entry_SYSCALL_64_after_hwframe+120
{ sum sqrt 1+til x }{ r:sum f 200000; r+:sum f each 2000#50000; r }
1 main
{ sum sqrt 1+til x }{ r:sum f 200000; r+:sum f each 2000#50000; r }
3 pool
        handle_softirqs+116
        __irq_exit_rcu+217
        irq_exit_rcu+14
        sysvec_apic_timer_interrupt+64
        asm_sysvec_apic_timer_interrupt+27
(worker)
1 main
k){$[-6h=@x;!x;-7h=@x;!x;-5h=@x;!"j"$x;'`type]}{ sum sqrt 1+til x }k){x'y}{ r:sum f 200000; r+:sum f each 2000#50000; r }
353 pool
(worker)
== end
```

- **The 1 s lines**, printed when L had a sample. Each percentage is samples x 100 / 99, so 100%
  is one CPU.
  - `main`: the main thread. Near 100% for long means main is using a whole CPU.
  - `pool` and `(3 thr)`: the `-s N` workers together (it can pass 100%), and how many were
    sampled that second. A worker's spin before it parks counts as CPU.
  - `kernel`: the part of `main` and `pool` sampled inside the kernel, not added on top.
  - `samples`: 61 to 72 a second, about 0.6 to 0.7 of a CPU in all.
- The seven lines sum to 458 samples; the 12 after the last line make the 470 in the tables.
- **`@thr`**: samples per thread id for the run; main's id is L's PID (114), the workers 112, 122
  and 122: similar CPU across workers (their spin counts too). **`@thk`**: of those, in the kernel
  (threads with none are left out): 8 of 470, 1.7%.
- **`== folded`**: `total 470` counts user and kernel samples; the rows sum to it. Each row is a
  count and the thread, then its kernel stack (up to 12 frames, innermost first; none for a sample
  in user code), then its q frames, innermost first and run together in the raw output (`./ltrace
  fold` and `svg` split them and put the outermost first).
  - `107 main`: inside `f`, `{ sum sqrt 1+til x }`, called through `k){x'y}` (L's own `each`) from
    the outer lambda.
  - `5 main`: main in the kernel's futex wake-up path while running `f`; the stack does not say
    which threads it woke.
  - The two `1 main` rows: `f` called directly, without `each`; and L's own `til` helper
    (`k){$[-6h=...`) inside `f` under `each`.
  - `353 pool (worker)`: workers running no q function of their own: a primitive's parallel chunk,
    or the spin before parking; `cpu` cannot tell the two apart.
  - `3 pool`: a timer interrupt landing on a busy worker.
- `[deeper]` marks more than six q frames, `[bad frame]` a stack that failed a validity check,
  `[no frame root]` an L build that exports no q frames.

**Next.** Most samples in `pool (worker)`: `pool` gives chunk times, busy time and skew; much worker
CPU with little chunk time suggests spinning (the two use different denominators, so do not compare
the percentages). Main busy in one function: `calls` gives elapsed time per q function, self and
inclusive, and call counts (keep it short); then vectorize the loop or move coarse `each` work to
`peach`. Kernel stacks: futex wake-ups `locks` and `pool`, page faults `faults`, file or socket
calls `files` or `ipc`. Few samples while queries are slow: `tsa` separates blocking, queueing and
idle; if blocking leads, `off` finds where.

**Cost:** low to moderate: 99 samples a second per CPU, one q-frame walk per L sample.

### `off`

Where does work block: in which q function, and on which kernel path? Use it after `tsa` shows a
blocking class (`lock`, `poll`, `file`, `fault`, `child`, `sleep` or `other`), or when queries
stall while the CPU is quiet. Each time an L thread comes back on a CPU, `off` adds the time it
was away, less its wait in the run queue, under its q frames and kernel stack. Captured on a
`-s 4` server whose 200 ms `.z.ts` runs `f[]` (`x:til 200000; sum x*x`), then `system "sleep 0.02"`:

```sh
sudo ./ltrace PID off 8
sudo ./ltrace PID off 8 > off.txt && ./ltrace svg off.txt > off.svg   # keep the run, then draw it
```

```text
ltrace: off on L PID for 8s; Ctrl-C stops and prints
Attached 12 probes

== Off-CPU ms, by class (runq and idle are not drawn)
  runq          0
  idle       5861
  lock          0
  poll        708
  file          0
  fault         1
  child         0
  sleep         0
  other       430

== folded ns total 1140099057: blocked (off-CPU) ns, by thread, class, q frames, kernel
64719614 main;other;
        finish_task_switch.isra.0+5
        schedule+51
        schedule_hrtimeout_range_clock+226
        schedule_hrtimeout_range+19
        do_poll.constprop.0+793
        do_sys_poll+495
        __x64_sys_poll+199
        x64_sys_call+5383
        do_syscall_64+135
        entry_SYSCALL_64_after_hwframe+120
{ f[]; system "sleep 0.02" }
11521274 main;other;
        finish_task_switch.isra.0+5
        schedule+51
        schedule_timeout+343
        __wait_for_common+149
        wait_for_completion_state+33
        kernel_clone+718
        __do_sys_clone3+246
        __x64_sys_clone3+22
        x64_sys_call+7242
        do_syscall_64+135
        entry_SYSCALL_64_after_hwframe+120
{ f[]; system "sleep 0.02" }
353790019 main;other;
        finish_task_switch.isra.0+5
        schedule+51
        schedule_hrtimeout_range_clock+226
        schedule_hrtimeout_range+19
        do_select+1746
        core_sys_select+1014
        do_pselect.constprop.0+233
        __x64_sys_pselect6+104
        x64_sys_call+3847
        do_syscall_64+135
        entry_SYSCALL_64_after_hwframe+120
(top level)
1081657 main;fault;
        finish_task_switch.isra.0+5
        schedule+51
        schedule_timeout+343
        __wait_for_common+149
        wait_for_completion_state+33
        kernel_clone+718
        __do_sys_clone3+246
        __x64_sys_clone3+22
        x64_sys_call+7242
        do_syscall_64+135
        entry_SYSCALL_64_after_hwframe+120
{ f[]; system "sleep 0.02" }
708986493 main;poll;
        finish_task_switch.isra.0+5
        schedule+51
        schedule_hrtimeout_range_clock+226
        schedule_hrtimeout_range+19
        do_poll.constprop.0+793
        do_sys_poll+495
        __x64_sys_poll+199
        x64_sys_call+5383
        do_syscall_64+135
        entry_SYSCALL_64_after_hwframe+120
{ f[]; system "sleep 0.02" }
== end
```

- **`PID`** stands for the L process ID, hidden in this capture. `off` prints no periodic line. A
  top-level evaluation on main over 50 ms prints a `SLOW` line split by state, as `tsa` does (the
  first 20 per 5 s, then a count); none here: no completed top-level evaluation it saw took over
  50 ms (one already running at attach is missed).
- **`== Off-CPU ms, by class`**: ms across all L threads, truncated (under 1 ms prints `0`). Only
  completed gaps count: a gap open at attach or at stop is skipped, so a parked worker that never
  wakes adds nothing.
  - `runq`: ready to run, waiting for a CPU. Taken out of blocked time and not drawn.
  - `idle` (5861): a parked worker, a worker yielding in its spin, main waiting in `select`,
    `poll` or `epoll` with no evaluation open, a console read. Not drawn. The table does not say
    which threads it came from.
  - `lock`: one of L's locks, or another *futex* wait (Linux's way to sleep until a shared value
    changes).
  - `poll` (708): a socket call, or `select`, `poll` or `epoll` inside an open evaluation (a
    client's reply, a `system` command's pipe).
  - `file`: file system calls (`read`, `write`, `open`, `fsync` and the like).
  - `fault` (1): an uninterruptible sleep in no recorded system call, usually a page fault or the
    memory map's lock.
  - `child`: `wait4` for a child process; `sleep`: `nanosleep`, `clock_nanosleep`.
  - `other` (430): any other system call (`clone3`, say), a stopped or traced thread, or a block
    whose system call was not recorded.
- **`== folded ns total 1140099057 ...`**: the section `./ltrace svg` and `./ltrace fold` read,
  blocked classes only (`runq` and `idle` left out). The total is counted apart from the rows; here
  the five rows sum to it, and to the table's 708 + 1 + 430 ms give or take truncation. Each entry
  sums every wait with the same thread, class, lock and stacks over the whole run, possibly over
  many ticks: `708986493` is 709 ms in all, which is how it stands beside no `SLOW` line.
- **An entry** is `<ns> <thread>;<class>;<lock>` (`main` or `pool`; the L lock's name only for
  `lock`), then up to 24 kernel frames, innermost first with `+offset`, then up to six q frames,
  innermost first (48 bytes each; `(top level)`, `(worker)`, `[deeper]`, `[bad frame]`,
  `[no frame root]` as in [Flame graphs](#flame-graphs)). `fold` and `svg` drop the offsets and put
  every path outermost first. `== end` marks a complete section; both reject a run without it.
  - `708986493 main;poll;`: main waited in `poll` for a descriptor to become ready, in
    `{ f[]; system "sleep 0.02" }`: consistent with the `system` command's pipe.
  - `64719614 main;other;`: the same `poll` stack and q frame, classed `other`: the recipe saw no
    system-call entry for these waits. A missed entry is one possible cause; the run cannot say.
  - `353790019 main;other;`: `pselect6` at `(top level)`, main's event loop between ticks, counted
    as `idle` when its entry is seen; here `other`, likewise.
  - `11521274 main;other;` and `1081657 main;fault;`: `clone3` waiting in `kernel_clone` under the
    timer function: main waiting for the child process to start. `clone3` is `other`; the 1.1 ms
    in `fault` is the same wait seen with no system call recorded.
- **Tracer cost**: kernel frames under `uprobe_notify_resume` (none here) are the tracer's own:
  L's probes trap, and threads that trap at once share a kernel lock.

Look closer when a blocking class grows against a normal day or fills a `SLOW` line, above all
`main` blocked under one of your functions (it holds up every query and timer); when `runq` rises
beside slow evaluations (CPU saturation, or the CPU limit of a *cgroup*, a Linux resource group);
at `lock` entries naming an L lock, disk paths under `file`, page-fault paths under `fault`; or
when the rows sum to less than the total (a full map: `./ltrace svg` reports the share missing).

**Next.** Draw the run with `./ltrace svg` and follow the widest paths. `poll` or `child` inside a
q function, as here: keep synchronous `system` calls and slow blocking calls to other processes
off the main thread, or make them asynchronous; slow peers or full sockets: `ipc`, `clients`.
`lock`: `locks` names the lock and its waiters (for `sym`, make symbols once before `peach`).
`file`: `files`. `fault`: read the kernel stack first; on a page-fault path, `faults` samples page
faults and counts major ones apart, and `heap` shows growth (the `clone3` stack here shows no page
fault). `other`: the kernel stack names the wait. `runq`: host CPU contention or cgroup limits,
and `tsa`. `sleep`: find the evaluation with `evals`. Little blocked time while L is slow: `tsa`,
then `cpu` or `calls`.

**Cost:** high: `tsa`'s cost plus a stack per L block; keep it to 10 s.

### `list`

Which probes does this L carry? `list` reads the probe notes in the PID's executable (with no PID it
first scans `/proc` for the one L) and exits. It attaches nothing, needs no bpftrace, accepts only
the optional argument `all`, and needs root. Use it before writing your own script, or to check
whether a process carries `l:eval__start`, the probe `ltrace` identifies L by.

```sh
sudo ./ltrace 391550 list         # the public probes of PID 391550
sudo ./ltrace 391550 list all     # internal ones too (not a stable interface)
```

```text
usdt:/proc/391550/exe:l:bang__done
usdt:/proc/391550/exe:l:bang__start
usdt:/proc/391550/exe:l:decode__done
usdt:/proc/391550/exe:l:decode__start
usdt:/proc/391550/exe:l:error
usdt:/proc/391550/exe:l:eval__done
usdt:/proc/391550/exe:l:eval__start
usdt:/proc/391550/exe:l:function__entry
usdt:/proc/391550/exe:l:function__return
usdt:/proc/391550/exe:l:heap__grow
usdt:/proc/391550/exe:l:load__done
usdt:/proc/391550/exe:l:load__start
usdt:/proc/391550/exe:l:lock__wait__done
usdt:/proc/391550/exe:l:lock__wait__start
usdt:/proc/391550/exe:l:mark
usdt:/proc/391550/exe:l:read__done
usdt:/proc/391550/exe:l:read__start
usdt:/proc/391550/exe:l:task__done
usdt:/proc/391550/exe:l:task__start
```

- **19 distinct public probes** (21 on an L with the conn probes) in alphabetical order; the order means nothing about time, and the
  output is the same whatever L is doing. `__start` and `__entry` mark the start of an operation,
  `__done` and `__return` its end.
- **Each line** is a bpftrace probe in four fields: `usdt` (a probe compiled into the program),
  `/proc/391550/exe` (the target, PID 391550), `l` (L's provider) and the probe name.
- **Eleven families** (the name before `__`; twelve with `conn`): `bang` `-N!` doors (L's numbered
  system functions, such as `-16!`, and `0N!`), `conn` links opened and closed, `decode` compressed
  column decodes, `error` raises (trapped ones
  too), `eval` evaluations, `function` q function calls, `heap` heap growth, `load` `\l` loads,
  `lock` contended waits on L's locks, `mark` the marks q places (`.dbg.probe`, `.dbg.tick`,
  `.dbg.tock`), `read` file and column reads, `task` the `-s N` pool's chunks.
- **`list all`** also prints L's internal `l:*` probes, which are not a stable interface.
- **A plugin's probes** follow, one block a file (since 0.4.2): the plugin's path under
  `/proc/PID/root`, its own provider, the name. Those of the C library are left out.

Recipes and your own scripts need `bang__start`: without it every recipe refuses with `this
ltrace needs an L build with the new probe format`. A count below 19 alone does not mean the build
is incompatible. A recipe that names a probe this L lacks (`conns` on an L without `conn__open`) is
refused before attaching: `conns needs an L build with the conn__open probe`. Common errors:
`PID: not an L` (neither the program nor a `libl` or `libembedl` it maps carries L's probes: check
the PID), `cannot read /proc/PID/exe` (check that the process exists and is visible),
`no running L found`, `several L; give a PID:` (each PID with its command line), and
`needs root`.

**Next.** `sudo ./ltrace setup --check` checks the host without installing anything; then the
first-minute recipes, or the recipe for a family: `evals` or `clients` (`eval`), `calls`
(`function`), `bangs`, `errors`, `heap`, `files` (`load`, `read`), `decodes`, `pool` (`task`),
`locks`. In your own script write `usdt:L_BIN:l:<probe>` ([Your own script](#your-own-script) lists
each probe's arguments); for marks of your own, call `.dbg.probe`, `.dbg.tick` or `.dbg.tock` and
attach to `l:mark`. No `bang__start`: use a compatible L build. No L probes found: check the PID
(`.z.i` in L) and that L is running.

**Cost:** attaches nothing: it reads the executable's probe notes once (and, with no PID, scans
`/proc` for L).

### `setup`

Is this host ready to run `ltrace`? Run it first on a new host or container, after a kernel or
permission change, or when a recipe refuses to start. `setup --check` never installs (and runs
without root, to show what non-root can see); plain `setup` also installs the tested bpftrace when
none works; `setup FILE` installs from an offline copy. It takes no PID and no seconds. Captured on
a test host running seven L processes:

```sh
sudo ./ltrace setup --check
```

```text
rc=0
PASS os+arch: linux x86_64
PASS config: CONFIG_UPROBE_EVENTS=y, CONFIG_BPF_SYSCALL=y
PASS root: euid 0
PASS bpftrace: v0.27.1 (pinned)
PASS bpf: loads and runs
PASS tools: all found
PASS cache: /var/cache/ltrace mode 755
WARN L: several L; give a PID:
  ...
PASS sched: BTF, schedstat, kprobe
ready: 8/9 passed, 1 warn, 0 failing
```

**Read the verdict, the last line, first.** Here every required check passed; the one warning
means you must choose which L to trace. `not ready` means at least one check failed. Recipes do
not consult the verdict, so some may still run, depending on which check failed.

- **`rc=0`** was added by the capture script: `setup`'s exit status, 0 when no row failed
  (warnings allowed), else 1. `setup` itself starts with `PASS os+arch`.
- **Rows** read `<STATUS> <check>: <detail>`, `PASS`, advisory `WARN`, or `FAIL` with a `fix:`
  line under it. All nine always run; [Setup details](#setup-details-and-requirements) gives what
  each one checks.
  - `config` prints `WARN config: cannot verify (no kernel config found)` when neither
    `/boot/config-RELEASE` nor `/proc/config.gz` is readable.
  - `bpftrace: v0.27.1 (pinned)`: the tested copy in `/var/cache/ltrace`. A tracer from `PATH` or
    `LTRACE_BPFTRACE` prints its path; an empty `LTRACE_BPFTRACE` is an error, with no other
    tracer tried.
  - `bpf: loads and runs`: the tracer loaded and ran a small program for 3 s. It attaches no
    uprobe; the first recipe proves that.
  - `cache: /var/cache/ltrace mode 755`: root-owned and not group- or world-writable.
- **`WARN L: several L; give a PID:`**, then one indented `PID  command line` row per L;
  the seven rows are left out here. With one L the row reads
  `PASS L: pid <PID>, 21 public probes: probe format ok` (19 on an L without the conn probes). It also warns when no L is found,
  `none visible without root`, or on an older probe format.
- **`PASS sched`**: BTF, scheduler statistics and a `finish_task_switch` kprobe target, which `tsa`
  and `off` need. A `WARN` means `setup` could not confirm them; other recipes do not depend on it.
- **Without root**, `root` fails, `bpf` is skipped with a warning, `bpftrace` may pass, warn or
  fail, and `L` may pass or warn.

**Next.** Several L: run `.z.i` in the L you want, and give that PID first, as in
`sudo ./ltrace 393283 errors 10` with your PID for 393283; then `clients 10` and `tsa 5`. A
`FAIL`: follow the `fix:` advice under it, then run `sudo ./ltrace setup --check` again. For
`FAIL bpftrace`, plain `sudo ./ltrace setup` installs only when `root`, `os+arch`, `tools` and
`cache` pass and `LTRACE_BPFTRACE` is unset (or give it the offline file). For `FAIL bpf`, check
the `bpftrace` and `tools` rows first; if both pass, look at kernel restrictions and permissions
([Troubleshooting](#troubleshooting)). `WARN sched`: use the recipes other than `tsa` and `off`.

**Cost:** attaches nothing to L: `--check` reads host files and processes and, as root, runs the
3 s self-test; plain `setup` downloads only when the `bpftrace` row fails.

### `support`

**The file it writes holds numbers about your L and your machine, and the names of your functions. It
holds no query, no string or symbol, and no name of a file, host or user. Function names are shown
whole, so a function named after a person, host or customer shows that name. Read it before you send it.**
ltrace sends nothing.

Somebody helps you with an L that is slow, hangs, runs out of memory, fails a query or crashed, and
cannot log in. `support` watches L for a while and writes one text file with everything that a helper
asks for. In one line: **run `sudo ./ltrace PID support 30` while the trouble lasts, read the file it
names, and attach that file to your ticket or mail to whoever supports your L.**

```sh
sudo ./ltrace PID support 30         # 1 to 300 seconds; 30 without a number
sudo ./ltrace PID support 30 nocpu   # without the CPU samples
sudo ./ltrace support /data/hdb      # a folder: L does not start, or is gone
```

From an L under test, whose clients sent a password in every query, link and login:

```text
== evals
   US IN ALL     COUNT  LONGEST US  KIND    TEXT: ***LENGTH#NUMBER, 127 most
     1468620      1191        1292  sync    ***18#82
       13733      1190          32  sync    ***8#84, begins with ***3#85
...
== errors
16:10:06  'type: ***8#5
    stack: bad2
    query: ***14#70
```

**`***18#82`** is a text of 18 characters, the 82nd different one that this file met. The same text has
the same number wherever it stands, so one sees that the slow query is also the one that fails. The
number is counted: nobody can compute the text from it. You can: the parts `evals`, `errors` and
`slow calls` of your own L tell you which query took that long, so if your helper needs to see the
query, **send its text yourself, beside the file**.

What the file holds:

- **The process**: command line, limits, control groups with their kills, the variables that change
  what L does (its own, the loader's, the allocator's and Python's, each value as a length and a number;
  no other variable is written), its build id and the SHA-256 of
  its image, memory, faults and bytes read, before and after.
- **What stands out**, first of all: how L ended and its last line, a hang and what it waits for, the
  most frequent error, where a log breaks or holds a message unlike the others, what took the most time and
  memory. These are rules of thumb; each line names the part that holds the proof.
- **Each thread, at the start and at the end**: its state, the call it waits in and on which file or
  link, the kernel's stack and L's q stack, each function by its number and length (47 bytes
  at most). In a hang both look the same.
- **Queries**: each by its number and length, with count, sum and longest; each call of 5 ms or more
  with its time of day, its CPU time (the rest it waited); which handle asked.
- **Errors** in L's own words, with q stack, the number of the query that ran, and how often; **memory** by the q stack that
  asked for it; **decodes** with codec, reason, stack and query; **CPU** samples by q stack and kernel
  stack; the pool, locks, links with their transport, whether a user was given, and why they closed.
- **Files**: file system, room, size, and **who else has the file open**; reads that failed; a log is
  read through, for about a minute each at most, and the file says where it breaks. Of a column: its type and length, not its values.
- **What L left behind**: its crash files, the last 200 lines of its output if that is a file, each
  by its number and length, and when the kernel wrote of memory, crashes and disks.
- **`support FOLDER`** uses no tracer and needs no root if you can read the folder: the sizes, dates
  and types of the files in it, its logs and crash files, the machine and the kernel's lines.
- **One rule for every text**: what comes from outside ltrace goes in as its length and number. That
  is each query, string, symbol, setting, argument, path, mount, host, user and program name, each line
  of output or of the kernel, and the text of an error that isn't one of L's own words. In words you see
  only: function names, L's error words, the names of probes, codecs and locks, versions, the kernel's
  own function names, and what the system's tools say of CPU, memory and disks. Before the file is
  written, each line passes a second check that lets out only words on ltrace's own list.
  Function names show whole, the keys of a dictionary in a namespace included (`.sessions.KEY`).
- **ltrace is root, so it opens regular files only**: no link and no pipe. A link is noted, not followed.
- **Cuts are named.** L itself cuts a query at 127 bytes, a function at 63 and a stack at 255 in its
  probes; a table shows 60 rows, `errors` the first 200 and then the count of all,
  `slow calls` 200 texts of the first 5000 calls, a map holds 4096 different texts, a part ends at 512 KB. The contents
  at the top say of each part whether it is complete, cut, or why it could not be read.
- **Each part stands alone.** Without a tracer, or with an L of the old probe format, the parts that
  need no probe are still written.
- **The tracer needs some seconds to attach**; the time you give counts from then. An L that ends before
  that is still reported, with what `/proc` held at the start.
- **The probes come off** when the time is up, at Ctrl-C, when the terminal closes, when L ends, or
  when L passes 20000 events in a second. After the last two the CPU sampler runs on until the time
  is up (Ctrl-C ends it at once; with `nocpu` there is none). Then the file is written.
- The file is new and readable by you alone (mode 0600, yours under `sudo`): ltrace takes its name at
  the start, fills it at the end and replaces no file and no link. C addresses in it stay numbers: a
  shipped L has no symbols, and its maker names them from the build id.

**Cost:** the probes of `support` cost L 8 to 10 us a query. Measured with one client that sends small
queries one after the other, L, client and tracer on cores of their own: `1+1` took 19 to 21 us without
`support` and 27 to 31 us with it. A server with 1000 such queries a second gives about 1% of one core
for it; one that does nothing else answers a third fewer while you trace. For queries of 0.5 ms and
more no difference stood out from the noise. The CPU samples added nothing that could be measured, so
`nocpu` is for a machine where a sampler on every CPU is not wanted.

**Memory:** reading a log takes as much memory as the log is large, up to 2 GB. If the machine is almost
out of memory, that can make it worse: copy the log to another of your machines and run
`./ltrace support FOLDER` there.

### `svg` and `fold`

`svg` draws the folded section that seven recipes print (`cpu`, `off`, `faults`, `heap`, `files`,
`locks`, `decodes`) as a self-contained SVG flame graph; `fold` prints it as folded stacks, one
line per path, frames outermost first joined by `;`, a space, then the weight. Neither needs root
or a running L; both read a saved run or standard input (up to 64 MiB) and skip every line outside
the folded section ([Flame graphs](#flame-graphs)). Captured from a `cpu` run on a `-s 4` server
whose timer runs `f[]`, `g[]` and `system "sleep 0.02"`:

```sh
sudo ./ltrace PID cpu 6 > cpu.txt
./ltrace fold cpu.txt
./ltrace svg cpu.txt > cpu.svg
```

```text
$ ltrace fold cpu.txt
main;{ f[]  g[]  system "sleep 0.02" };{[] y:til 3000000  sum y mod 7} 5
pool;(worker) 19
fold_rc=0
svg_rc=0

$ ls -la cpu.svg
-rw-rw-r-- 1 ubuntu ubuntu 1303 Dec 13 04:34 cpu.svg

$ head -c 300 cpu.svg
<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="112" font-family="monospace" font-size="12"><text x="10" y="20" font-size="15">on-CPU samples at 99 Hz, by thread, q frames, kernel</text><text x="10" y="38">24 samples in all</text><g><title>{[] y:til 3000000  sum y mod 7} (5 samples, 20.

$ cat cpu.txt (the tool's stdout for the capture, full)
04:34:19  main   1%  pool    4% (3 thr)  kernel   0%  samples 5
04:34:20  main   1%  pool    4% (3 thr)  kernel   0%  samples 5
04:34:21  main   1%  pool    4% (3 thr)  kernel   0%  samples 5
04:34:22  main   1%  pool    4% (3 thr)  kernel   0%  samples 5

== Samples at 99 Hz, by thread (kernel: of those, in the kernel)
@thr[414126]: 5
@thr[414131]: 5
@thr[414129]: 5
@thr[414130]: 9

== folded samples total 24: on-CPU samples at 99 Hz, by thread, q frames, kernel
19 pool
(worker)
5 main
{[] y:til 3000000; sum y mod 7}{ f[]; g[]; system "sleep 0.02" }
== end
```

- **`main;{ f[]  g[]  system "sleep 0.02" };{[] y:til 3000000  sum y mod 7} 5`**: 5 samples, about
  10.1 ms of CPU each, on the main thread in the inner function, called from the timer function.
  `fold` put the q frames outermost first and replaced each `;` inside a frame's text with a space
  (`f[]; g[]` became `f[]  g[]`), so `;` only separates frames. No kernel frames: no sample landed
  in the kernel (kernel frames are put outermost first too, their `+offset` dropped).
- **`pool;(worker) 19`**: 19 samples on the pool threads (5 + 5 + 9 in `@thr`), running none of
  your functions: a primitive's parallel chunk or the spin before parking, which `cpu` cannot tell
  apart.
- **`fold_rc=0`, `svg_rc=0`**: exit statuses printed by the capture script, not by the tools. Both
  accepted the section; that does not mean every stack was recorded.
- **`ls`, `head`**: a 1303-byte SVG with no script. Its title is the folded header; `24 samples in
  all` sums the drawn rows (an `ns` section is shown in ms). Hover a bar for its captured name
  (for `cpu`, at most 48 bytes of each q function), weight and share: `5 / 24` is 20.83%, cut off
  here at byte 300. Narrow bars may have short or no labels.
- **`cat cpu.txt`**: the run `fold` and `svg` read. The four 1 s lines account for 20 samples
  (each `%` is samples x 100 / 99, 100% being one CPU); the total of 24 holds four more, possibly
  from the last, partial second. `@thr` gives each thread's samples. In the folded block, `19 pool`
  and the `(worker)` under it are one record, and `5 main` with the two function texts after it is
  another: invisible separators mark records and frames, so process the original file, not a copy
  pasted from a terminal.
- **Reading the graph**: ignore the full-width `all` bar at the bottom and follow the widest
  branches up; each box includes the boxes above it. Here `pool` and `(worker)` are the same 19
  samples.

Look closer at a subtitle `; X% of the total is not drawn (a map was full)` (the rows sum to less
than the separately counted total, usually because the tracer's stack table filled), at a frame
taking a much larger share than on a normal day, at `[deeper]`, `[bad frame]` or `[no frame root]`
frames, and at `fold: no '== end': the run was cut short` or `fold: want one folded section` (a
truncated run, or none or several runs in one file).

**Next.** `pool;(worker)` wide, as here: `pool` measures the completed chunks and their busy time;
high worker CPU with little chunk time suggests spinning (the two use different denominators). One
q function wide on `main`: a short `calls` run gives its call counts and elapsed time, excluding and
including the functions it calls. Few samples while queries are slow: that can be blocking, waiting
for a CPU or idleness; `tsa` tells them apart, and if blocking leads,
`sudo ./ltrace PID off 10 | ./ltrace svg > off.svg`. A map-full subtitle: copy the recipe, raise
`max_map_keys`, and run the copy.

**Cost:** none on L: both run offline, without root, on saved or piped text; the cost is that of
the recipe that made the run.

## Flame graphs

A flame graph stacks each call path as a tower of boxes, outermost at the bottom; a box's width is
its share of what was measured (CPU samples, blocked time, bytes, faults). Left to right is
alphabetical, not time. *Folded stacks* are the same data as text: one line per path, the frames
outermost first joined by `;`, a space, then the weight.

Seven recipes end with a folded section. `./ltrace svg` draws it as a self-contained SVG (hover a
box for its weight); `./ltrace fold` prints the folded stacks for other flame-graph tools, Gregg's
`flamegraph.pl` among them. Neither needs root or a running L; both read a saved run or a pipe:

```sh
sudo ./ltrace cpu 10 | tee cpu.txt | ./ltrace svg > cpu.svg
./ltrace fold cpu.txt > cpu.folded
```

| recipe | weight | a path, outermost first |
|---|---|---|
| `cpu` | on-CPU samples, 99 a second per CPU | thread (`main`, `pool`); q frames; kernel stack |
| `off` | blocked ns (run-queue time and idle are totalled at stop, not drawn) | thread; class; for `lock` the L lock; q frames; kernel stack |
| `faults` | page faults (1 in 100 sampled, each counting 100) | thread; q frames |
| `heap` | KB grown | the q stack |
| `files` | read ns (outermost reads) | the q stack |
| `locks` | wait ns | lock; the q stack |
| `decodes` | whole-column decode ns | codec; the q stack |

*q frames* are read from the stopped thread: up to six, 48 bytes of each function's text,
`[deeper]` past six. A *q stack* comes from L's own probe and leaves L's internal functions out.
`(top level)` marks main running none of your functions, `(worker)` a pool thread running none of
its own: a primitive's parallel chunk, or the spin before it parks (the two cannot be told apart
here; `pool` gives the chunks' busy time). `cpu` on the same server running
`{sum sqrt til x} peach 64#200000` every 50 ms:

```text
$ sudo ./ltrace 371455 cpu 5 > cpu.txt
22:48:34  main   5%  pool   70% (7 thr)  kernel   0%  samples 75
$ ./ltrace fold cpu.txt
main;{{sum sqrt til x} peach 64#200000};k){x':y} 1
main;{{sum sqrt til x} peach 64#200000};k){x':y};{sum sqrt til x} 19
pool;{sum sqrt til x} 127
pool;(worker) 152
```

Each section carries a total counted apart from its rows; when a map filled up, the SVG says how
much is missing (raise `max_map_keys` in a copy of the recipe). `cpu` and `faults` sample, so they
run without bpftrace's `-p` (which would sample the main thread alone) and use no L probe: they
read the q frames from the frame root L exports, `l_frames`.

## Setup details and requirements

`setup` (also spelled `--setup`) runs nine checks and prints one row each, `PASS`, `FAIL` or
`WARN`, with a suggested fix under each `FAIL`:

| check | passes when | fix printed on FAIL |
|---|---|---|
| `os+arch` | the binary runs on Linux x86-64 | use Linux x86-64 |
| `config` | `CONFIG_UPROBE_EVENTS=y` and `CONFIG_BPF_SYSCALL=y` in `/boot/config-RELEASE` or `/proc/config.gz` (`WARN` if neither is readable) | use a kernel with both |
| `root` | it runs as root | `sudo ./ltrace setup` |
| `bpftrace` | the pinned copy in the cache, or a bpftrace 0.27.1 or newer on `PATH`; prints its version and path (`WARN` without root when the pinned copy is present and the cache is safe: its version is checked as root) | `sudo ./ltrace setup` |
| `bpf` | root only (`WARN`, skipped, otherwise): the tracer loads and runs a small program for 3 s, stopped by `SIGINT` like a recipe (a `sum()`, a per-CPU map read, a range loop), so lockdown, a missing capability or seccomp fail here; it attaches no uprobe, so the first recipe proves attaching | run as root with `CAP_BPF`, `CAP_PERFMON` and `CAP_SYS_ADMIN` (for `unshare`); check `/sys/kernel/security/lockdown` |
| `tools` | `unshare`, `timeout`, `sha256sum`, and `curl` or `wget` are on `PATH` (a `FAIL` names the missing ones) | install coreutils, util-linux and curl |
| `cache` | `/var/cache/ltrace` is root-owned and not group- or world-writable (absent is a pass) | the `chown`/`chmod` command |
| `L` | advisory: one running L, its public probes and its probe format (`WARN` when none, several, an older format, or without root) | |
| `sched` | advisory: what `tsa` and `off` need to read a thread's run-queue time: the kernel's BTF (`/sys/kernel/btf/vmlinux`), scheduler statistics (`/proc/self/schedstat`, `CONFIG_SCHED_INFO`) and a `finish_task_switch` symbol to probe (`WARN` without them; every other recipe runs) | |

- **Verdict.** The last line counts the rows: `ready: 9/9 passed, 0 warn, 0 failing`, or
  `not ready: ...` when a row failed. The exit status is 0 only when no row failed; an advisory
  `WARN` can stand beside `ready`.
- **Without root**, `./ltrace setup --check` still runs: the `root` row fails (so the verdict is
  `not ready`), `bpf` is skipped, `bpftrace` may warn or fail, and `L` may warn.
- **What it installs.** `setup --check` never installs. Plain `setup`, as root, installs only when
  the `bpftrace` row failed, the `tools` and `cache` rows passed and `LTRACE_BPFTRACE` is unset:
  it downloads the tested bpftrace (v0.27.1, 195 MB), checks its SHA-256, and unpacks it into
  `/var/cache/ltrace` (596 MB after, about 800 MB while it runs), replacing a pinned copy whose
  tracer fails, then runs every check again and reports that second pass. With a working tracer
  already in place, it installs nothing.
- **Offline.** Copy
  [`bpftrace-x86_64`](https://github.com/bpftrace/bpftrace/releases/download/v0.27.1/bpftrace-x86_64)
  over and run `sudo ./ltrace setup ./bpftrace-x86_64`. The same checksum is checked, and a file
  that fails it installs nothing. The same conditions apply: the `tools` row still asks for `curl`
  or `wget` on `PATH`, and the file is used only when the `bpftrace` row failed.
  `setup FILE --check` is refused.

Requirements, in full:

- Linux on x86-64 with uprobes and BPF (`CONFIG_UPROBE_EVENTS`, `CONFIG_BPF_SYSCALL`). Tested on
  Ubuntu 24.04, kernel 6.8. L builds for other architectures carry no probes.
- An L build with the current probe format: nineteen public probes in eleven families, and for
  `conns` and the peer columns of `clients` and `ipc` the conn family's two more. `setup`'s `L`
  row and every run check the format before attaching, and a run refuses a recipe whose probes the
  L lacks.
- root, to attach.
- bpftrace 0.27.1 or newer (the version the recipes were tested on). Older versions can drop
  `count()` and `sum()` updates when two CPUs add to the same key at once, and mis-order `END`
  output.
- `sha256sum`, `unshare` and `timeout` (coreutils and util-linux), and `curl` or `wget`.

## Your own script

Write `L_BIN` where the program path goes and `L_PID` where the pid goes; `ltrace` puts in the
right ones. A script with a `profile:` or `software:` probe runs without `-p`: filter it with
`/pid == L_PID/` and add no `usdt:` probe.

```sh
echo 'usdt:L_BIN:l:eval__start { @evals[arg2] = count(); }' > my.bt
sudo ./ltrace my.bt 3
```
```text
ltrace: my.bt on L 3181220 for 3s; Ctrl-C stops and prints
Attached 1 probe


@evals[3]: 100
```

**To change a built-in recipe**, copy its `.bt` from `recipes/` in this repository, edit the
constants its `Tune:` comment names (thresholds, the `interval:s:5` period), and run the copy as
above. `tsa` and `off` share the scheduler block on the line `L_SCHED`, and `cpu`, `faults` and
`off` the q-frame walk on the line `L_WALK`; `ltrace` fills both from its own built-in copies of
`recipes/sched.inc` and `recipes/frames.inc`, so editing those files changes nothing. To change
the 50 ms SLOW threshold of `tsa` or `off`, paste `sched.inc`'s text in place of the `L_SCHED`
line in your copy and edit it there.

`sudo ./ltrace list` prints the public probes of the running L; `list all` prints every probe, and
the internal ones are not a stable interface. The arguments follow one rule: `arg0` is the subject
(a name, text or path: `str(arg0)`), `arg1` is `dur_ns` on every `__done` probe and on
`function__return` (0 when it began before the tracer attached), and a raw L value comes last, at
most five arguments. On `conn__close`, `dur_ns` is 0 only when no tracer had `conn__close` armed at
the link's open: a link opened under an earlier tracer session closes with its real life, though
`ltrace conns` still shows that close as `?`, untimed, since it saw no open:

| probe | arguments |
|---|---|
| `eval__start` / `eval__done` | `text, handle, kind, head, msg` / `text, dur_ns, handle, kind, head` (kind 0 sync, 1 async, 2 script, 3 console, 4 http, 5 timer) |
| `function__entry` / `function__return` | `name, ns, arity, flags, argv` / `name, dur_ns, ret_type, flags, result` (flags: 1 raised, 2 L's own, 4 an adverb run) |
| `load__start` / `load__done` | `path` / `path, dur_ns, is_err` |
| `read__start` / `read__done` | `path` / `path, dur_ns, is_err, qstack` |
| `decode__start` / `decode__done` | `codec, total, first, count, type` / `codec, dur_ns, count, total, qstack` |
| `task__start` / `task__done` | `slot, lo, hi` / `slot, dur_ns, lanes` |
| `lock__wait__start` / `lock__wait__done` | `lock_name, lock_id` / `lock_name, dur_ns, lock_id, qstack` (lock names above) |
| `bang__start` / `bang__done` | `n, text, x` / `n, dur_ns, is_err` (`-16!` is 16; `0N!` is -2147483648) |
| `heap__grow` | `bytes, total, kind, qstack, addr` (kind 0 a small-block chunk, 1 a large block; bytes < 0 a large block returned) |
| `error` | `text, qstack` |
| `mark` | `name, val_str, kind, x` (kind 0 `.dbg.probe`, 1 `.dbg.tick`, 2 `.dbg.tock`) |
| `conn__open` / `conn__close` | `peer, handle, transport, flags, user` / `peer, dur_ns, handle, transport, why` (transport 0 tcp, 1 uds, 2 shm, 3 rdma; flags 1 dialled, 3 a one-shot; why 0 `hclose`, 1 one-shot, 2 died) |

A `qstack` is the thread's q call stack, outermost first, joined by `;`, L's own functions left out
(`(top level)` outside yours, `(worker)` on a pool thread running none). The raw values (`msg`,
`argv`, `result`, `x`) are L values: the top 6 bits a type tag, the low 58 bits a payload
(`arg & 0x3ffffffffffffff`).

Do not end a script with `exit()`: give seconds instead. bpftrace 0.27.1 left a session running in
1 of 120 runs that ended with `exit()`.

## What a recipe costs

**In one line:** a recipe costs what its probes fire. Each event costs about 0.6 us plus the
recipe's own work, so run the high-cost recipes for 10 s (`sudo ./ltrace calls 10`) and the
moderate ones for minutes.

While nobody traces, each probe site is a counter load, a compare and a branch not taken.
Measured on a Zen 4 server: within noise on ordinary code, about +0.8% cycles on 10 million calls
of a trivial lambda with the JIT, and about +3% interpreted (2.3 cycles a call). Attached, each
event traps for about 0.6 us plus its arguments and the recipe's work (about 2.3 us an event for a
small script):

| tier | recipes | what fires | advice |
|---|---|---|---|
| only when contended | `locks` | a wait for a lock another thread holds | nothing fires while no lock is contended; cost grows with contention |
| low | `files`, `conns` | each `\l` load and file or column read; each link opened or closed | cost follows the rate of loads and reads, or of links |
| low to moderate | `evals`, `clients`, `heap`, `errors` | one or two events per message, console line, HTTP request or timer tick; their own probes carry the q stack, so no `function__*` | fine on typical servers; a large `\l` fires per script line |
| low to moderate | `support` | one event per evaluation, error, heap growth, decode window, pool chunk, file read, lock wait and link; a second tracer samples the CPU 99 times a second; no `function__*` | stops by itself above 20000 events a second |
| low to moderate | `cpu`, `faults` | a timer sample (99 a second per CPU) or 1 page fault in 100; each L sample reads its q frames | fine for a few minutes |
| moderate | `tsa`, `ipc` | every context switch and system call on the host (tracepoints are global; `-p` filters inside the program), or every socket call | fine for minutes on typical servers |
| high | `calls`, `pool`, `top`, `bangs`, `decodes`, `off` | `function__*` per lambda call, `task__done` per parallel chunk, `decode__done` per window of a compressed column, a kernel stack per block | time-box: `sudo ./ltrace calls 10` |

**Measurements on one host.** `tsa`, `off` and `ipc` cost every process on the host, not only L.
They were measured on the Zen 4 host (96 CPUs, kernel 6.8), each attached to an idle L, against no
tracer, interleaved over 3 rounds; the load was a pipe and a socket ping-pong pinned to one CPU
(2 switches and 4 system calls a round trip) and `dd bs=1` (2 system calls a byte), none of them
L:

| recipe | each system call, any process | each context switch, any process | each system call of L |
|---|---|---|---|
| `tsa` | +195 ns (`dd`: 1134 -> 1523 ns a byte) | +330 ns (pipe: 8595 -> 10036 ns a trip) | +525 ns |
| `off` | +195 ns | +365 ns (pipe: 10102 ns a trip) | +535 ns |
| `ipc` | +40 to 60 ns (`dd`: 1210 ns a byte); a send or receive about +240 ns (socket trips are noisy: +50 to +390) | none | +90 ns |

The last column is an L loop of 200000 `hcount` calls (3 system calls each): 754 ms untraced,
1069 ms under `tsa`, 1075 under `off`, 809 under `ipc`. That host ran 50 to 80 thousand system
calls and 15 to 20 thousand switches a second, so `tsa` cost it about 1.5 to 2.3% of one CPU. `cpu`
and `faults` (a timer sample, 1 page fault in 100) were not measured.

On a large code base `calls` can reach bpftrace's map limit: raise it, e.g.
`sudo BPFTRACE_MAX_MAP_KEYS=65536 ./ltrace calls 10`.

## Limits

What ltrace 0.4.2 does not do, and the way round each:

- **Map keys.** bpftrace holds 4096 keys a map by default; `conns`, `clients` and `ipc` set 65536.
  `ipc` keeps 2 keys a link in its per-link byte map (tx and rx), so about 32000 links a run;
  `clients` one key a row (handle, link, kind), about 65000 rows; `conns` one a peer row. Past the
  limit, updates to new keys are dropped: a row can be missing or show partial counts. For more:
  `sudo BPFTRACE_MAX_MAP_KEYS=262144 ./ltrace PID ipc 60`.
- **5 s counts.** A periodic line reads its counters, then zeroes them; an event between the two is
  in neither line. The tables at stop count it.
- **Probe names a run checks.** Before attaching, a run refuses a program that names an `l:` probe
  the L lacks, matched as bpftrace 0.27.1 matches (`*` takes each piece's first match: `eval__*t`
  matches nothing). In your own FILE.bt a quoted name (`l:"eval__start"`) reads as absent and is
  refused: write it unquoted. A name with a `-` tail or a spec without the `l` provider is not
  checked; bpftrace itself refuses those.
- **`max_strlen` in your copy of a recipe.** Some recipes do not compile at some larger lengths
  (`tsa`, `off` and `clients` at 200, for example): the compiler in bpftrace 0.27.1 then calls a
  function that BPF does not have, and bpftrace says `The produced ELF is not a valid BPF object`.
  Try another length; the lengths the recipes ship with all run.
- **Block markers.** Wherever `L_SCHED`, `L_WALK` or `L_CONN?` ends a line of your own FILE.bt,
  ltrace pastes its block there, inside a comment too: do not use those words.
- **Handles.** A link is keyed by its handle and its number on that handle; any fd number works.

## Troubleshooting

- **`several L; give a PID`**: every running process with L's probes counts, any build.
  Pass the PID from `.z.i` first: L prints its own.
- **`no running L found: start one, or give its PID (.z.i)`**: none is visible. In a container,
  run with `--pid=host`.
- **`cannot read /proc/4000000/exe`**, **`1: not an L`**: the PID is gone, or is not an L. A program
  is an L once it has loaded `libl` or `libembedl`: attach after that.
- **`this ltrace needs an L build with the new probe format`**: that L predates the probes this
  release reads.
- **q frames read `[no frame root]`**: this L exports no `l_frames`; `cpu` and `off` still
  count, by thread and kernel stack. `[bad frame]` marks a sample whose frames changed while they
  were read.
- **`WARN sched`**: the kernel has no BTF, no scheduler statistics (`CONFIG_SCHED_INFO`) or no
  `finish_task_switch` to probe; `tsa` and `off` cannot run, every other recipe can.
- **A script's `cpu` sees only the main thread**: it gave `-p` to a `profile:` probe. Drop it and
  filter on `pid`.
- **`bpftrace 0.20.2 is too old (need v0.27.1): run  sudo ./ltrace setup`**: Ubuntu 24.04 ships
  0.20.2, which cannot parse the recipes. Run `setup`. To use another bpftrace, pass it through
  sudo: `sudo LTRACE_BPFTRACE=/opt/bpftrace ./ltrace evals` (sudo drops your environment).
- **`needs root: sudo ./ltrace list`**: run it with `sudo`. `help`, `-V`, `svg`, `fold` and
  `setup --check` need no root.
- **`FAIL bpf`**: the tracer could not load and run a small program. Causes: kernel lockdown, a
  container without `CAP_BPF`, `CAP_PERFMON` and `CAP_SYS_ADMIN` (the tracer runs under `unshare`),
  a seccomp profile, or a kernel too old for per-CPU map reads.
- **No FUSE**: not needed. `setup` unpacks the bpftrace AppImage once and `ltrace` runs the
  unpacked copy in a private mount namespace. Do not run the AppImage's `AppRun` by hand as root
  without `unshare --mount --propagation private`: it leaves a tmpfs mount behind each run.
- **`checksum mismatch; nothing installed`**: the download or the file is not the tested
  bpftrace. Fetch it again.
- **`unsafe cache`**: `/var/cache/ltrace`, its pinned directory and the `AppRun` launcher must be
  owned by root and not group- or world-writable; `setup` prints the `chown`/`chmod` that fixes it.
- **Containers**: `--pid=host`, and `CAP_BPF`, `CAP_PERFMON` and `CAP_SYS_ADMIN` (the last for
  `unshare`). If `unshare` is refused, allow mount namespaces (the tracer always runs under
  `unshare --mount`).
- **BusyBox `timeout`** has no `--preserve-status`: leave out the seconds and press Ctrl-C.

## Build from source

Rust 1.97.1, std only, no dependencies:

```sh
rustup target add x86_64-unknown-linux-musl --toolchain 1.97.1
cargo +1.97.1 build --locked --release --target x86_64-unknown-linux-musl
```

Copyright 2026. All rights reserved, L Labs, PBC.
