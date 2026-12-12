# ltrace: Linux x86-64 only

`ltrace` watches a running L through the probes built into every L binary, without stopping or
restarting it. You name a question (`top`, `evals`, `heap`, `errors`, ...) and it finds the L,
attaches, and prints the answer in plain units (ms, MB, rates, named kinds and locks); you need no
bpftrace knowledge. On macOS, read the same probes with DTrace on an unpacked L build: see L's probe
guide (`docs/PROBES.md`, section 7).

This ltrace (0.3.0) needs an L with the new probe ABI, n21 or later: nineteen probes in eleven
families, every done carrying its own duration, q names and q stacks as text. On an older L
(lv4-beta-20261210-2 and earlier) it refuses to attach and says so: use ltrace 0.2.0 there
(`https://lv1.sh/api/download/20261210/tools/ltrace-x86_64`, sha256
`133b808459d2dfa749db84680bb588f71c69f2145badee3c7d868ed9086cc783`).

## Install

One static binary (v0.3.0):

```sh
curl -fsSLo ltrace https://github.com/l-labs/ltrace/releases/download/v0.3.0/ltrace-x86_64
echo "aed14ebf3cdcade6335a655b75b03ea82f421099c01f62c3a4c76b95f5062da9  ltrace" | sha256sum -c
chmod +x ltrace
./ltrace setup --check        # what this host lacks; installs nothing, needs no root (as a user, the tracer and `bpf` rows WARN)
sudo ./ltrace setup           # the same checks, then installs bpftrace if that check failed
```

`setup` (also spelled `--setup`) runs eight checks and prints one row each, `PASS`, `FAIL` or `WARN`,
with the exact command to run under each `FAIL`:

| check | passes when | fix printed on FAIL |
|---|---|---|
| `os+arch` | the binary runs on Linux x86-64 | use Linux x86-64 |
| `config` | `CONFIG_UPROBE_EVENTS=y` and `CONFIG_BPF_SYSCALL=y` in `/boot/config-RELEASE` or `/proc/config.gz` (`WARN` if neither is readable) | use a kernel with both |
| `root` | it runs as root | `sudo ./ltrace setup` |
| `bpftrace` | the pinned cache, or a bpftrace 0.27.1 or newer on `PATH`; prints its version and path (`WARN` without root when the pinned cache is present and safe: its version is checked as root) | `sudo ./ltrace setup` |
| `bpf` | root only (`WARN` skipped otherwise): the tracer loads and runs, for 3 s, stopped by `SIGINT` like a recipe, a program using `sum()`, a per-CPU map read and a range loop, so lockdown, a missing capability or seccomp fail here; it attaches no uprobe, so attaching is first proven by a recipe | run as root with `CAP_BPF`, `CAP_PERFMON` and `CAP_SYS_ADMIN` (for `unshare`); check `/sys/kernel/security/lockdown` |
| `tools` | `unshare`, `timeout`, `sha256sum`, and `curl` or `wget` are on `PATH` | install coreutils, util-linux and curl |
| `cache` | `/var/cache/ltrace` is root-owned and not group/other writable (absent is a pass) | the `chown`/`chmod` command |
| `L` | advisory: one running L, its public probes and its probe ABI (`WARN` when none, several, or an L older than n21) | |

The last line is `ready: N/8`, with `(K warn)` when an advisory row warned, or `not ready: K
failing`; the exit status is 0 only when every required check passes. `setup --check` never
installs. Plain `setup`, as root, installs only when the `bpftrace` row failed, the `tools` and
`cache` rows passed and `LTRACE_BPFTRACE` is unset: it downloads the tested bpftrace (v0.27.1,
195 MB), checks its SHA-256, and unpacks it into `/var/cache/ltrace` (596 MB after, about 800 MB
while it runs), replacing a pinned directory whose tracer fails, then runs every check again and
reports that second pass. Run again, it installs nothing. Offline, copy
[`bpftrace-x86_64`](https://github.com/bpftrace/bpftrace/releases/download/v0.27.1/bpftrace-x86_64)
over and run `sudo ./ltrace setup ./bpftrace-x86_64`: the same checksum runs, and a file that fails
it installs nothing. `setup FILE --check` is refused.

Always type `./ltrace`, with the path. Many distributions ship an unrelated `ltrace` (a library
call tracer), and `sudo ltrace` finds that one first.

## Help

`./ltrace`, `./ltrace -h`, `./ltrace --help` and `./ltrace help` print the usage and the recipe
list; `./ltrace help RECIPE` says what one recipe asks, how to read its output, what it costs, and
how to run it. Neither needs root. `./ltrace -V` prints the version and the pinned bpftrace.

```text
$ ./ltrace help evals
evals (recipes/eval_latency.bt)
asks: Which queries are slow (>50ms)? Eval latency by kind, handle?
read: SLOW line: ms, kind, hN, text; 5s line: evals/s, avg, max.
cost: Low-moderate: eval__done only, ~2.3us an event; prod-safe.
run:  sudo ./ltrace evals 10  (no 10: Ctrl-C stops; PID first if several L)
```

## Quick start

With one L running on the box:

```sh
sudo ./ltrace top 30          # what is L doing now: 2 s blocks, then a session summary
sudo ./ltrace evals           # slow queries as they happen; Ctrl-C prints the summary
```

Every recipe is silent while L is idle and prints only what happened: a named line the moment
something worth seeing occurs (`SLOW`, `GROW`, `WHOLE`, `ERR`, `LOAD`, `READ`, `LONG WAIT`,
`SLOW DOOR`; the first 20 per 5 s, then a count), a one-line summary every 5 s (2 s for `top`)
while there is activity, and its tables (histograms and top-N maps, units in their names) when it
stops.
Give a number of seconds to stop and print on its own (`sudo ./ltrace evals 10`); the count starts
at launch, so about the first second goes to attaching. Without one,
Ctrl-C stops and prints. L never notices either way.

## Recipes

| recipe | answers | probes | cost | tune (in `recipes/`) |
|---|---|---|---|---|
| `top` | what L is doing right now, every 2 s of activity: evals (rate, avg, max and the slowest text), your q functions by inclusive time, heap growth and the q stack of the latest, errors with their q stack, decodes (whole columns), pool busy %, `-N!` doors, lock waits; session totals at the end | `eval__done`, `function__return`, `heap__grow`, `error`, `decode__done`, `task__done`, `bang__done`, `lock__wait__done` | high (time-box when busy) | `interval:s:2` in `top.bt` |
| `evals` | which queries are slow (> 50 ms, with kind, handle and text) and how eval latency is spread: a histogram by kind, counts by handle and kind, slow texts by total time | `eval__done` | low to moderate | `50000000` (ns), `interval:s:5` in `eval_latency.bt` |
| `clients` | who is loading L: per source (kind and handle) evals, rate, busy ms, share % and the slowest text, every 5 s and for the session; a client's `\l` stays on its row (`workload` works too) | `eval__start`, `eval__done` | low to moderate | `interval:s:5` in `workload.bt` |
| `calls` | which q functions eat the time (self and inclusive us, calls) and which spike (slowest call); L's own `k){...}` and `.q.*` listed apart from yours | `function__entry`, `function__return` | high (time-box, e.g. `10`) | `interval:s:5` in `function_time.bt` |
| `heap` | whether L's heap grows, how fast, small chunks vs large blocks, and which q stack and eval grew it | `heap__grow`, `eval__*` | low to moderate | `interval:s:5` in `heap.bt` |
| `decodes` | which compressed columns L realised, by codec (`sym:dict:2b`, `num:packed:frame:8b`), flagging whole columns (>= 1000 lanes) with time, q stack and eval | `decode__done`, `eval__*` | high on a compressed database (time-box) | `1000` (lanes), `interval:s:5` in `decodes.bt` |
| `errors` | every error raised (trapped `@[...]` ones too): a line the first time each error and q stack pair fires, a 5 s rate, top errors by q stack and by eval | `error`, `eval__*` | low to moderate | `interval:s:5` in `errors.bt` |
| `files` | where `\l` loads (self vs inclusive ms, with depth) and file and column reads spend time, slow reads (> 5 ms) with their q stack, failures | `load__*`, `read__*` | low | `5000` (us), `interval:s:5` in `files.bt` |
| `pool` | whether the `-s N` worker pool is busy, idle or skewed across slots: busy %, slowest task, skew, per-slot tasks, busy time and lanes | `task__done` | high (time-box, e.g. `10`) | `interval:s:5` in `pool.bt` |
| `locks` | which internal locks threads wait on (by name, e.g. `sym`), waits and time by lock and q stack, > 10 ms alerts, threads still waiting at the end | `lock__wait__start`, `lock__wait__done` | zero until contended (safe 24/7) | `10000` (us), `interval:s:5` in `locks.bt` |
| `bangs` | which `-N!` doors are hot or slow: time by door number, calls, time and raises by door and calling q function, > 10 ms alerts with the argument | `bang__*`, `function__*` | high (time-box; a copy without `function__*` is cheap) | `10000` (us), `interval:s:5` in `bangs.bt` |

The file stems (`eval_latency`, `workload`, `function_time`) work as recipe names too. To tune a
recipe, copy it from `recipes/` (its header says what it asks, how to read it and what it costs),
edit it, and run the copy as your own script.

### What a recipe costs

While nobody traces, each probe site is a counter load, a compare and a branch not taken. L's probe
guide (`docs/PROBES.md`, section 8) measured it on a Zen 4 server: within noise on ordinary code, about
+0.8% cycles on 10 million calls of a trivial lambda with the JIT, and about +3% interpreted (2.3
cycles a call). Attached, each event traps for about 0.6 us plus its arguments and the recipe's own
work (about 2.3 us an event for a small script), so the cost is the event rate of the probes a
recipe uses:

| tier | recipes | why | advice |
|---|---|---|---|
| zero when healthy | `locks` | fires only when a lock is contended | safe to leave running |
| low | `files` | fires on `\l` and on file and column reads | safe on a production server |
| low to moderate | `evals`, `clients`, `heap`, `errors` | one or two events per message, console line, HTTP request or timer tick; their own probes carry the q stack, so no `function__*` | fine on typical servers; a large `\l` fires per script line |
| high | `calls`, `pool`, `top`, `bangs`, `decodes` | `function__*` per lambda call, `task__done` per parallel chunk, `decode__done` per window of a compressed column | time-box: `sudo ./ltrace calls 10` |

On a large code base `calls` can reach bpftrace's map limit: raise it, e.g.
`sudo BPFTRACE_MAX_MAP_KEYS=65536 ./ltrace calls 10`.

## Your own script

Write `L_BIN` where the program path goes; `ltrace` puts in the right one.

```sh
echo 'usdt:L_BIN:l:eval__start { @evals[arg2] = count(); }' > my.bt
sudo ./ltrace my.bt 3
```
```text
ltrace: my.bt on L 3181220 for 3s; Ctrl-C stops and prints
Attached 1 probe


@evals[3]: 100
```

`sudo ./ltrace list` prints the 19 public probes of the running L. `list all` prints every probe;
the internal ones are not a stable interface. The arguments follow one rule: `arg0` is the subject
(a name, text or path: `str(arg0)`), `arg1` is `dur_ns` on every done and return (0 when it began
before the tracer attached), a raw L value comes last, at most five:

| probe | arguments |
|---|---|
| `eval__start` / `eval__done` | `text, handle, kind, head, msg` / `text, dur_ns, handle, kind, head` (kind 0 sync, 1 async, 2 script, 3 console, 4 http, 5 timer) |
| `function__entry` / `function__return` | `name, ns, arity, flags, argv` / `name, dur_ns, ret_type, flags, result` (flags: 1 raised, 2 L's own, 4 an adverb run) |
| `load__start` / `load__done` | `path` / `path, dur_ns, is_err` |
| `read__start` / `read__done` | `path` / `path, dur_ns, is_err, qstack` |
| `decode__start` / `decode__done` | `codec, total, first, count, type` / `codec, dur_ns, count, total, qstack` |
| `task__start` / `task__done` | `slot, lo, hi` / `slot, dur_ns, lanes` |
| `lock__wait__start` / `lock__wait__done` | `lock_name, lock_id` / `lock_name, dur_ns, lock_id, qstack` (`fcw`, `mc`, `fkp`, `frp`, `mx`, `sd`, `et`, `mg`, `sym`, `x4pc`) |
| `bang__start` / `bang__done` | `n, text, x` / `n, dur_ns, is_err` (`-16!` is 16; `0N!` is -2147483648) |
| `heap__grow` | `bytes, total, kind, qstack` (kind 0 a small-block chunk, 1 a large block) |
| `error` | `text, qstack` |
| `mark` | `name, val_str, kind, x` (kind 0 `.dbg.probe`, 1 `.z.tick`, 2 `.z.tock`) |

A `qstack` is the thread's q call stack, outermost first, joined by `;`, L's own functions left out
(`(top level)` outside yours, `(worker)` on a pool thread running none). The raw values (`msg`,
`argv`, `result`, `x`) are L values: the top 6 bits a tag, the low 58 a payload
(`arg & 0x3ffffffffffffff`); L's probe guide (`docs/PROBES.md`, section 4) says how to read them,
and covers every probe with a worked example. Its `mytimers.bt` times your own
`.z.tick`/`.z.tock` phases (`sudo ./ltrace mytimers.bt`).

Do not end a script with `exit()`: give seconds instead. bpftrace 0.27.1 left a session running in
1 of 120 runs that ended with `exit()`.

## Finding the PID

When one L runs, `ltrace` finds it. When several do, it lists them and attaches to none:

```text
$ sudo ./ltrace list
ltrace: several L processes; give a PID:
  2707911  ./l_l64
  3000417  /tmp/tmp.gR6YOsDN6d/l_l64 -q -s 4
  ...
```

L tells you its own PID: print `.z.i` in its session, or `h".z.i"` from a client holding handle
`h`. From a shell, `ps -ef` lists processes (a packed L shows as `memfd:`, so `pgrep -x l` can
miss it). Put the PID first:
`sudo ./ltrace 3000417 evals`. `setup`'s `L` row says whether it sees one, several or none.

## Requirements

- Linux on x86-64 with uprobes and BPF (`CONFIG_UPROBE_EVENTS`, `CONFIG_BPF_SYSCALL`); the `bpf`
  check proves the tracer loads and runs a program (the first recipe proves the uprobe attach).
  Tested on Ubuntu 24.04, kernel 6.8. Linux
  arm64 builds of L carry no probes.
- root, to read a packed L's `/proc/PID/exe` and to attach.
- bpftrace 0.27.1 or newer (the version the recipes were tested on): `sudo ./ltrace setup`
  installs it. Older versions can drop `count()` and `sum()` updates when two CPUs add the same
  key at once, and mis-order `END` output.
- `curl` or `wget` for `setup` (or the offline file), and `sha256sum`, `unshare` and `timeout`
  (coreutils and util-linux).

`./ltrace setup --check` tells you which of these the host lacks.

## Troubleshooting

- **`several L processes; give a PID`**: every running process with L's probes counts, any build.
  Pass the PID from `.z.i` first.
- **`no running L found: start one, or give its PID (.z.i)`**: none is visible. In a container,
  run with `--pid=host`.
- **`no process 4000000`**, **`process 1 has no L probes`**: the PID is gone, or is not an L.
- **`this ltrace needs an L with the new probe ABI (n21 or later); ...`**: that L predates the
  probe ABI this release reads. Use ltrace 0.2.0 with it (link above).
- **`bpftrace 0.20.2 is too old (need v0.27.1): run  sudo ./ltrace setup`**: Ubuntu 24.04 ships
  0.20.2, which cannot parse the recipes. Run `setup`. To use another bpftrace, pass it through
  sudo: `sudo LTRACE_BPFTRACE=/opt/bpftrace ./ltrace evals` (sudo drops your environment).
- **`needs root: sudo ./ltrace list`**: run it with `sudo`. `help`, `-V` and `setup --check` need
  no root.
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
