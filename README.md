# ltrace: Linux x86-64 only

`ltrace` watches a running L through the probes built into every L binary, without stopping or
restarting it. You name a question (`top`, `evals`, `heap`, `errors`, ...) and it finds the L,
attaches, and prints the answer in plain units (ms, MB, rates, named kinds and locks); you need no
bpftrace knowledge. On macOS, read the same probes with DTrace on an unpacked L build: see L's probe
guide (`docs/PROBES.md`, section 7).

## Install

One static binary (v0.2.0):

```sh
curl -fsSLo ltrace https://lv1.sh/api/download/20261210/tools/ltrace-x86_64
echo "133b808459d2dfa749db84680bb588f71c69f2145badee3c7d868ed9086cc783  ltrace" | sha256sum -c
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
| `L` | advisory: one running L with its probes (`WARN` when none, or several) | |

The last line is `ready: N/8`, with `(K warn)` when an advisory row warned, or `not ready: K
failing`; the exit status is 0 only when every required check passes. `setup --check` never
installs. Plain `setup`, as root, installs only when the `bpftrace` row failed, the `tools` and
`cache` rows passed and `LTRACE_BPFTRACE` is unset: it downloads the tested bpftrace (v0.27.1, 195 MB), checks its SHA-256,
and unpacks it into `/var/cache/ltrace` (596 MB after, about 800 MB while it runs), replacing a pinned
directory whose tracer fails, then runs every check again and reports that second pass. Run again, it
installs nothing. Offline, copy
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
asks: Which queries are slow (>50ms)? Eval p50/p95/p99, time by kind?
read: SLOW line: ms, hN/kind, text; 5s line: rate, p50/p95/p99, max.
cost: Low-moderate: eval__start/done only (~0.6us each); prod-safe.
run:  sudo ./ltrace evals 10  (no 10: Ctrl-C stops; PID first if several L)
```

## Quick start

With one L running on the box:

```sh
sudo ./ltrace top 30          # what is L doing now: 2 s blocks, then a session summary
sudo ./ltrace evals           # slow queries as they happen; Ctrl-C prints the summary
```

Every recipe is silent while L is idle and prints only what happened: a named line the moment
something worth seeing occurs (`SLOW`, `GROW`, `WHOLE`, `ERR`, `LOAD`, `READ`, `LONG WAIT`), a
one-line summary every 5 s (2 s for `top`) while there is activity, and a table when it stops.
Give a number of seconds to stop and print on its own (`sudo ./ltrace evals 10`); the count starts
at launch, so about the first second goes to attaching. Without one,
Ctrl-C stops and prints. L never notices either way.

## Recipes

| recipe | answers | probes | cost | tune (in `recipes/`) |
|---|---|---|---|---|
| `top` | what L is doing right now: 2 s eval rate and p50/p95/p99, slowest text, top q functions, heap growth, errors, decodes, pool busy %; at the end, an `Unfinished at stop (still running, or L exited inside it)` line when the latest top-level eval has no done after 50 ms | `eval__*`, `function__*`, `heap__grow`, `error`, `decode__*`, `task__*` | high (time-box when busy) | `interval:s:2` in `top.bt` |
| `evals` | which queries are slow (> 50 ms) and what eval latency (p50/p95/p99/max) looks like every 5 s; at the end, time by kind (self time, so shares sum to 100%) and an `Unfinished at stop (still running, or L exited inside it)` line when the latest top-level eval has no done after 50 ms | `eval__start`, `eval__done` | low to moderate | `50000` (us), `interval:s:5` in `eval_latency.bt` |
| `clients` | who is loading L right now: evals/s, busy ms, share %, max ms, and a sample query by handle (`hN`) and kind; each eval's self time goes to the source that started its top-level eval, so a client's `\l` stays on its row and shows as each script line finishes (one long line shows when it ends; `top` and `evals` list it as unfinished if you stop first) (`workload` works too) | `eval__start`, `eval__done` | low to moderate | `interval:s:5` in `workload.bt` |
| `calls` | which q functions eat the time (self/incl ms, calls, avg, max) and which spike; L's own `k){...}` listed apart from yours | `function__entry`, `function__return` | high (time-box, e.g. `10`) | `interval:s:5` in `function_time.bt` |
| `heap` | whether L's heap is growing, MB/s, small chunks vs large blocks, and which function or eval caused it | `heap__grow`, `eval__*`, `function__*` | moderate to high (drop `function__*` for low cost) | `heap.bt` |
| `decodes` | which compressed columns L realised, by type/codec (`sym/dict`, `long/frame`), flagging whole columns (>= 1000 lanes) with time and caller | `decode__*`, `eval__*`, `function__*` | moderate to high | `1000` (lanes), `interval:s:5` in `decodes.bt` |
| `errors` | every error raised (trapped `@[...]` ones too): a line the first time each error/function pair fires, a 5 s rate, top errors by function and eval | `error`, `eval__*`, `function__*` | moderate to high (drop `function__*` for low cost) | `interval:s:5` in `errors.bt` |
| `files` | where `\l` loads (self vs inclusive ms) and file/column opens spend time, with slow reads (> 5 ms) and the eval that asked | `load__*`, `read__*`, `eval__*` | low | `5000` (us), `interval:s:5` in `files.bt` |
| `pool` | whether the `-s N` worker pool is busy, idle, stealing chunks or skewed across slots, plus task p50/p95/p99 | `task__start`, `task__done` | high (time-box, e.g. `10`) | `interval:s:5` in `pool.bt` |
| `locks` | which internal locks threads wait on (by name, e.g. `symbol-table`), waits, total ms, p99, > 10 ms alerts, and a note of waits still in flight at the end | `lock__wait__start`, `lock__wait__done` | zero until contended (safe 24/7) | `10000` (us), `interval:s:5` in `locks.bt` |

The file stems (`eval_latency`, `workload`, `function_time`) work as recipe names too. To tune a
recipe, copy it from `recipes/` (its header says what it asks, how to read it and what it costs),
edit it, and run the copy as your own script.

### What a recipe costs

A probe costs nothing measurable while nobody traces (one `nop`; at most 0.01% more instructions
over eight workloads). Attached, each event traps for about 0.6 us plus the recipe's own work, so
the cost is the event rate of the probes a recipe uses:

| tier | recipes | why | advice |
|---|---|---|---|
| zero when healthy | `locks` | fires only when a lock is contended | safe to leave running |
| low | `files` | fires on `\l` and the first open of a column | safe on a production server |
| low to moderate | `evals`, `clients` | two events per message, console line, HTTP request or timer tick | fine on typical servers; a large `\l` fires per script line |
| moderate to high | `heap`, `errors`, `decodes` | their own probes are rare, but `function__*` fires on every q lambda call | time-box (`sudo ./ltrace heap 30`), or copy the recipe without `function__*` |
| high | `calls`, `pool`, `top` | `function__*` per lambda call, `task__*` per parallel chunk | time-box: `sudo ./ltrace calls 10` |

On a large code base `calls` can reach bpftrace's map limit: raise it, e.g.
`sudo BPFTRACE_MAX_MAP_KEYS=65536 ./ltrace calls 10`.

## Your own script

Write `L_BIN` where the program path goes; `ltrace` puts in the right one.

```sh
echo 'usdt:L_BIN:l:eval__start { @evals[arg1] = count(); }' > my.bt
sudo ./ltrace my.bt 3
```
```text
ltrace: my.bt on L 3181220 for 3s; Ctrl-C stops and prints
Attached 1 probe


@evals[3]: 100
```

`sudo ./ltrace list` prints the 17 public probes of the running L. `list all` prints every probe
(497 in the current release); the internal ones are not a stable interface.

| probe | arguments |
|---|---|
| `eval__start` / `eval__done` | `handle, kind, K` / `handle` |
| `function__entry` / `function__return` | `argv` (the argument array; `argv[0]` is the function) / `result` |
| `load__start` / `load__done` | `path` |
| `read__start` / `read__done` | `path` |
| `decode__start` / `decode__done` | `view, first lane, lane count` / `view` |
| `task__start` / `task__done` | `slot, lo, hi` / `slot` |
| `lock__wait__start` / `lock__wait__done` | `lock` (1 working directory, 2 file-map cache, 3 file-path key table, 4 path-prefix memo, 5 mapped-column arena, 6 database symbol files, 7 enum tables, 8 large-block memory cache, 9 symbol table, 10 compression plan cache) |
| `heap__grow` | `bytes, total, kind` (0 a small-block chunk, 1 a large block) |
| `error` | `es`, the error text |
| `mark` | `name, x, kind` (0 `.dbg.probe`, 1 `.z.tick`, 2 `.z.tock`) |

Reading a `K` argument: its top 6 bits are a tag and the low 58 bits a payload
(`arg & 0x3ffffffffffffff`). With tag 0 the payload `p` points at a vector's elements; its type is
the `int16` at `p - 28` and its count the `int64` at `p - 24`. A char vector (type 10) has no
terminating NUL: read it with `str(p, count + 1)`. A symbol atom has tag 11 and its low 58 bits point at
its NUL-terminated name (`str(p)`): a message `` (`upd;`t;x) `` is a list whose first element names the
function, and the recipes print `upd` for it. L's probe guide (`docs/PROBES.md` in L's
documentation) covers every probe with a worked example; its `mytimers.bt` times your own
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
- **`unsafe cache`**: `/var/cache/ltrace`, its pinned directory and the `AppRun` launcher must be owned by root and not
  group- or world-writable; `setup` prints the `chown`/`chmod` that fixes it.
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
