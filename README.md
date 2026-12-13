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
(an older L is refused before attaching). `setup` installs the tracer, bpftrace 0.27.1, if the host
lacks it.

## Install

```sh
curl -fsSLo ltrace https://github.com/l-labs/ltrace/releases/download/v0.3.1/ltrace-x86_64
echo "4509d0e6018c789a858effc8937b8c1711c1cf8ceec474c9abe9aa0a842ac95b  ltrace" | sha256sum -c
chmod +x ltrace
sudo ./ltrace setup           # check the host; install bpftrace 0.27.1 if none works
sudo ./ltrace evals 10        # queries over 50 ms for 10 s, then latency by kind and handle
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
  second goes to attaching. Without a number, Ctrl-C stops it.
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

Grouped as `./ltrace help` lists them. Cost is per event, so it grows with the event rate; the
[costs](#what-a-recipe-costs) section has the measurements.

**Workload: what is L being asked to do?**

| recipe | question | cost | flame graph |
|---|---|---|---|
| `top` | What is L doing now? Every 2 s of activity: evals, top q functions, heap growth, errors, decodes, pool, doors, lock waits; session totals at stop. | high | |
| `evals` | Which queries take over 50 ms, and how is latency spread by kind (sync, async, script, console, http, timer) and handle? | low to moderate | |
| `clients` | Which source (a client handle, a script, the console, a timer) keeps L busiest: evals, busy ms, share? | low to moderate | |
| `calls` | Which q functions take the most time (self and inclusive), and which have a slow single call? L's own functions are listed apart. | high | |
| `bangs` | Which `-N!` doors are hot or slow, and which q function calls them? | high | |

**USE: is a resource busy, saturated or failing?**

| recipe | question | cost | flame graph |
|---|---|---|---|
| `errors` | Which errors does L raise, even ones `@[...]` traps, from which q stack and evaluation? | low to moderate | |
| `heap` | Is L's heap growing, how fast, small chunks or large blocks, and which q stack grew it? | low to moderate | KB grown |
| `files` | Where do `\l` loads and file and column reads spend their time? Which reads take over 5 ms? | low | read ns |
| `decodes` | Which compressed columns does L decode, and which does it decode whole (1000 lanes or more)? | high on a compressed database | decode ns |
| `pool` | Is the `-s N` worker pool busy, idle or skewed across slots? | high under parallel load | |
| `locks` | Which of L's internal locks do threads wait on, for how long, from which q stack? | only on a contended wait | wait ns |
| `ipc` | Which sockets move bytes, fill up (a send that gets `EAGAIN`), hit EOF or fail? | moderate, host-wide | |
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
  `fkp` file-path table, `frp` path-prefix memo, `x4pc` compression plan cache.

The file stems (`eval_latency`, `workload`, `function_time`) work as recipe names too.

```text
$ ./ltrace help evals
evals (recipes/eval_latency.bt)
asks: Which queries are slow (>50ms)? Eval latency by kind, handle?
read: SLOW line: ms, kind, hN, text; 5s line: evals/s, avg, max.
cost: Low-moderate: one eval__done per eval, about 2.3 us each.
run:  sudo ./ltrace evals 10  (or Ctrl-C)
```

### Thread states (tsa)

Each time a thread leaves a CPU, `tsa` splits the gap until it returns into time in the run queue
(read from the kernel's own count, so no wakeup is traced) and time blocked, classed by what the
thread was doing when it left: an L lock wait, the system call in flight, or the task state.

| class | meaning | next |
|---|---|---|
| `run` | on a CPU (a worker's spin before it parks counts here; its yields there are idle) | `cpu` |
| `runq` | ready to run, waiting for a CPU | host CPU contention or a cgroup CPU limit |
| `idle` | a parked worker, a worker's yield in its spin, main waiting for a client with no eval open, a console read | the client load |
| `lock` | an L lock wait, or another futex wait (a worker parks the way a C library mutex waits, so a worker blocked on a mutex that is not one of L's probed locks reads as idle) | `locks`, then `off` |
| `poll` | a socket call, or select/poll inside an eval (a client's reply, a `system` command's pipe) | `ipc` and `clients`, or `off` |
| `file` | read, write, open, fsync | `files`, then `off` |
| `fault` | blocked in no system call: a page fault, or the memory map's lock (another thread's `mmap`, `mprotect` or `brk`; a probe's own trap takes it too, so under a high probe rate part of it is the tracer's: `off` shows that under `uprobe_notify_resume`) | `faults`, then `off` |
| `child` | waiting for a child process (`wait4`) | `off` |
| `sleep` | `nanosleep` | `evals`: who sleeps |
| `other` | the rest, including a stopped or traced thread | `off` |

- The 5 s rows and the per-thread table cover the whole run; a SLOW line covers one top-level
  evaluation over 50 ms on the main thread.
- At each 5 s line and at stop, a thread still on a CPU has its run so far booked, so a busy
  thread that never switches is still counted.
- `largest` leaves idle aside (idle wins only when nothing else was seen), so parked workers do
  not hide main's lock wait. Idle is inferred from the call and the thread: the kernel cannot tell
  idle from waiting.
- A thread that never switched during the run is absent (`cpu` sees it), and an eval begun before
  the tracer attached is not seen open.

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
- An L build with the current probe format: nineteen public probes in eleven families. `setup`'s
  `L` row and every run check the format before attaching.
- root, to read a packed L's `/proc/PID/exe` and to attach.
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
most five arguments:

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
| `heap__grow` | `bytes, total, kind, qstack` (kind 0 a small-block chunk, 1 a large block) |
| `error` | `text, qstack` |
| `mark` | `name, val_str, kind, x` (kind 0 `.dbg.probe`, 1 `.z.tick`, 2 `.z.tock`) |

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
| low | `files` | each `\l` load and file or column read | cost follows the rate of loads and reads |
| low to moderate | `evals`, `clients`, `heap`, `errors` | one or two events per message, console line, HTTP request or timer tick; their own probes carry the q stack, so no `function__*` | fine on typical servers; a large `\l` fires per script line |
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

## Troubleshooting

- **`several L processes; give a PID`**: every running process with L's probes counts, any build.
  Pass the PID from `.z.i` first. From a shell, `ps -ef` lists processes; a packed L shows as
  `memfd:` (an in-memory executable), so `pgrep -x l` can miss it.
- **`no running L found: start one, or give its PID (.z.i)`**: none is visible. In a container,
  run with `--pid=host`.
- **`no process 4000000`**, **`process 1 has no L probes`**: the PID is gone, or is not an L.
- **`this ltrace needs an L build with the new probe format`**: that L predates the probes this
  release reads.
- **q frames read `[no frame root]`**: this L exports no `l_frames`; `cpu`, `off` and `faults`
  still count, by thread and kernel stack. `[bad frame]` marks a sample whose frames changed
  while they were read.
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
- **Packed L, and plain bpftrace finds no probes**: the released L runs from a deleted in-memory
  file (`readlink /proc/PID/exe` prints `/memfd: (deleted)`), so the file you started lists no
  probes, and `bpftrace -l 'usdt:*:*:*' -p PID` prints none. Name `/proc/PID/exe` instead, as
  `ltrace` does: `sudo bpftrace -l 'usdt:/proc/PID/exe:l:*'`. Only root can read it.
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
