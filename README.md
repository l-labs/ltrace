# ltrace

`ltrace` watches a running L through the probes built into every L binary, without stopping or
restarting it. You name a question (`evals`, `heap`, `errors`, ...) and it finds the L, attaches,
and prints the answer; you need no bpftrace knowledge.

## Install

One static binary for Linux x86-64. Download it and its checksum from the
[v0.1.0 release](https://github.com/l-labs/ltrace/releases/tag/v0.1.0) (or
`gh release download v0.1.0 -R l-labs/ltrace`), then:

```sh
sha256sum -c SHA256SUMS
chmod +x ltrace-x86_64 && mv ltrace-x86_64 ltrace
sudo ./ltrace setup
```
```text
ltrace: bpftrace v0.27.1 ready at /var/cache/ltrace/c8d570302725bd1a3ed2f23bfa8d83dd78bde95daa98856279343052db5799c9
```

`setup` runs once. It downloads the tested bpftrace (v0.27.1, 195 MB), checks its SHA-256, and
unpacks it into `/var/cache/ltrace` (596 MB after, about 800 MB while it runs). It took 5.2 s on a
fresh server; run again, it only says `ready`. Offline, copy
[`bpftrace-x86_64`](https://github.com/bpftrace/bpftrace/releases/download/v0.27.1/bpftrace-x86_64)
over and run `sudo ./ltrace setup ./bpftrace-x86_64`: the same check runs (3.2 s). A file that fails
it installs nothing. A bpftrace 0.23.3 or newer already on `PATH` works without `setup`.

Always type `./ltrace`, with the path. Many distributions ship an unrelated `ltrace` (a library
call tracer), and `sudo ltrace` finds that one first.

## Quick start

With one L running on the box:

```sh
sudo ./ltrace evals
```
```text
ltrace: evals on L 3160007; Ctrl-C stops and prints
Attached 3 probes
^C

@evals_by_handle_kind[0, 2]: 2
@evals_by_handle_kind[0, 3]: 417
@latency_us[2]:
[4, 8)                 1 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[8, 16)                1 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|

@latency_us[3]:
[4, 8)                25 |@@@@@@@@@@@@@                                       |
[8, 16)               94 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[16, 32)              83 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@       |
[32, 64)              94 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@|
[64, 128)             56 |@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@                      |
[128, 256)            18 |@@@@@@@@@                                           |
[256, 512)             3 |@                                                   |
[512, 1K)              1 |                                                    |
[1K, 2K)              29 |@@@@@@@@@@@@@@@@                                    |
[2K, 4K)              10 |@@@@@                                               |
[4K, 8K)               0 |                                                    |
[8K, 16K)              0 |                                                    |
[16K, 32K)             4 |@@                                                  |
```

It runs until Ctrl-C, then prints and detaches; L never notices. `@evals_by_handle_kind[0, 3]: 417`
is 417 evaluations from handle 0 of kind 3. The kinds: 0 a sync message (`.z.pg`), 1 async
(`.z.ps`), 2 a script line, 3 a console line, 4 HTTP, 5 a timer tick (`.z.ts`). `@latency_us[3]`
is how long the kind-3 evaluations took, in microseconds: 327 of the 417 took 8 to 128 µs, and four
took 16 to 32 ms. An evaluation over 50 ms also prints a `SLOW` line with its text.

Give a number of seconds to stop and print on its own: `sudo ./ltrace evals 10`.

## Recipes

`./ltrace` with no argument prints the usage and this list; it needs no root.

| recipe | answers | probes | tune (in `recipes/`) |
|---|---|---|---|
| `evals` | how long L takes to answer, by kind; the text of each evaluation over 50 ms | `eval__start`, `eval__done` | `50000` (µs) in `eval_latency.bt` |
| `workload` | evaluations per second, by client handle and kind | `eval__start` | `interval:s:1` in `workload.bt` |
| `calls` | which q functions run, how often, inclusive and exclusive time | `function__entry`, `function__return` | |
| `slow` | each q function's latency histogram, count, mean, total and max | `function__entry`, `function__return` | |
| `errors` | every error raised, trapped or not, by text, your function and the innermost one | `error`, `function__*` | |
| `heap` | each heap growth: when, how much, the total, and your function that caused it | `heap__grow`, `function__*` | |
| `files` | `\l` time by file, and file and column read time by path | `load__*`, `read__*` | |
| `decodes` | which compressed columns were decoded, in which evaluation and function, and whether whole | `decode__start`, `eval__*`, `function__*` | |
| `pool` | worker tasks, lanes and busy time per slot, and the elapsed span | `task__start`, `task__done` | |
| `locks` | which locks threads waited on, how often and how long | `lock__wait__*` | |
| `timers` | your `.z.tick`/`.z.tock` phases per thread, and `.dbg.probe` counts | `mark` | |

`calls`, `slow`, `decodes` and `pool` fire on every call or chunk: on a busy server give them
seconds (`sudo ./ltrace calls 10`). `heap`, `files`, `locks` and `timers` print nothing until L does
that thing; silence from `locks` means no contention. Functions shown as `k){...}` are L's own.
Function text is cut at 60 characters; `evals` cuts evaluation text at 120.

To tune a recipe, copy it from `recipes/` (each file's header explains its output), edit it, and run
the copy as your own script. The file stems (`eval_latency`, `function_time`, `fn_latency`,
`mytimers`) work as recipe names too.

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
terminating NUL: read it with `str(p, count + 1)`. L's probe guide (`docs/PROBES.md` in L's
documentation) covers every probe with a worked example.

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

L tells you its own PID: `.z.i` in its session, or `h".z.i"` from a client holding handle `h`. Put
it first: `sudo ./ltrace 3000417 evals`.

## Requirements

- Linux on x86-64, with uprobes and BPF in the kernel (`CONFIG_UPROBE_EVENTS`,
  `CONFIG_BPF_SYSCALL`). Tested on Ubuntu 24.04, kernel 6.8. Linux arm64 builds of L carry no
  probes.
- root, to read a packed L's `/proc/PID/exe` and to attach.
- bpftrace 0.23.3 or newer: `sudo ./ltrace setup` installs 0.27.1. Older versions can drop
  `count()` and `sum()` updates when two CPUs add the same key at once.
- `curl` or `wget` for `setup` (or the offline file), and `sha256sum`, `unshare` and `timeout`
  (coreutils and util-linux).

A probe costs nothing measurable while nobody traces (one `nop`; at most 0.01% more instructions
over eight workloads). Attached, each event costs about 0.6 µs, and 2.3 µs with `timers`' work.

## Troubleshooting

- **`several L processes; give a PID`**: every running process with L's probes counts, any build.
  Pass the PID from `.z.i` first.
- **`no running L found: start one, or give its PID (.z.i)`**: none is visible. In a container,
  run with `--pid=host`.
- **`no process 4000000`**, **`process 1 has no L probes`**: the PID is gone, or is not an L.
- **`bpftrace 0.20.2 is too old (need 0.23.3): run  sudo ./ltrace setup`**: Ubuntu 24.04 ships
  0.20.2, which cannot parse the recipes. Run `setup`. To use another bpftrace, pass it through
  sudo: `sudo LTRACE_BPFTRACE=/opt/bpftrace ./ltrace evals` (sudo drops your environment).
- **`needs root: sudo ./ltrace list`**: run it with `sudo`.
- **No FUSE**: not needed. `setup` unpacks the bpftrace AppImage once and `ltrace` runs the
  unpacked copy. To run the AppImage by hand without FUSE, set `APPIMAGE_EXTRACT_AND_RUN=1`.
- **Packed L, and plain bpftrace finds no probes**: the released L runs from a deleted in-memory
  file (`readlink /proc/PID/exe` prints `/memfd: (deleted)`), so the file you started lists no
  probes, and `bpftrace -l 'usdt:*:*:*' -p PID` prints none. Name `/proc/PID/exe` instead, as
  `ltrace` does: `sudo bpftrace -l 'usdt:/proc/PID/exe:l:*'`. Only root can read it.
- **`checksum mismatch; nothing installed`**: the download or the file is not the tested
  bpftrace. Fetch it again.
- **`unsafe cache`**: `/var/cache/ltrace` and everything under it must be owned by root and not
  group- or world-writable.
- **Many distinct keys** (`calls` on a large code base): raise bpftrace's map limit, e.g.
  `sudo BPFTRACE_MAX_MAP_KEYS=65536 ./ltrace calls 10`.
- **Containers**: `--pid=host` and `CAP_BPF` with `CAP_PERFMON` (or `CAP_SYS_ADMIN`). If `unshare`
  is refused, install a bpftrace 0.23.3+ that is not an AppImage and pass `LTRACE_BPFTRACE`.
- **BusyBox `timeout`** has no `--preserve-status`: leave out the seconds and press Ctrl-C.
- **macOS**: `ltrace` is Linux only. The same probes are read there by DTrace, on an unpacked L
  build (the macOS release refuses tracers): see L's probe guide, §7.

## Build from source

Rust 1.97.1, std only, no dependencies:

```sh
rustup target add x86_64-unknown-linux-musl --toolchain 1.97.1
cargo +1.97.1 build --locked --release --target x86_64-unknown-linux-musl
```

Copyright 2026. All rights reserved, L Labs, PBC.
