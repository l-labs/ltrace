# ltrace examples: eleven real captures, every recipe

Every file here was captured on a live L process. Nothing is illustrative. Each directory holds the
workload (`*.q`), `cmd.txt` (the exact commands, with the real pids), `out.txt` (the raw ltrace output of
every recipe in the case, in order), the app's own `*.log`, `NOTE.md` (what it shows and the line that
tells the story), and for the flame-graph recipes the raw capture plus `*.svg` and `*.folded`.

| nn | use case | recipe(s) | the aha | files |
|----|----------|-----------|---------|-------|
| 01 | Which q function burns the CPU (risk report) | `top`, `calls`, `cpu` + `svg` + `fold` | `meanMove` is called 40x per report: 3412 calls, 99.7% of the self time. After the fix it is called 94 times and uses 24x less time | work.q fix.q out.txt cpu.raw cpu.svg cpu.folded |
| 02 | One quiet client stalls the quote server | `clients`, `evals` | h6 sends 58 evals and holds 99% of busy time (3944 ms); h5 sends 1160 evals and holds 0% | srv.q cli.q out.txt |
| 03 | Memory grows after every batch | `heap` | +107 MB in 15 s, 101 MB of it in `ingest;saveBatch;makeMarks` (retained, `.Q.w` used tracks it) | work.q out.txt |
| 04 | Logging a size decodes a compressed column | `decodes`, `bangs` | `WHOLE sym:dict:2b 1000000 lanes` in `wireSize` every tick; `-8!` takes 2.1 ms a call; `count x` never decodes | work.q out.txt |
| 05 | The import succeeds but loses rows | `errors` | 1600 trapped `'badqty` a second in `importLots;safeQty;readQty`, while the job reports `in 1200 out 800` | work.q out.txt |
| 06 | Loading a small HDB is slow | `files` | the hidden `warm.q` takes 90% of each `\l` (211 of 236 ms); the 128 file reads total 9.6 ms | work.q out.txt |
| 07 | Low CPU, missed SLA | `tsa`, `off` + `svg` + `fold` | every tick: `SLOW 123 ms: poll 98%`; 4.38 s blocked in `poll` under `fetchRisk`'s `system"sleep 0.12"` | work.q out.txt off.raw off.svg off.folded |
| 08 | Eight threads do not give 8x | `pool`, `locks` | pool busy 18.5% and skew 5.3x (one slot busy 7.64 of 7.65 s); new symbols in `peach`: 6634 `sym` lock waits a second, 2.78 s waited in 8 s | pool.q locks.q out.txt |
| 09 | A mapped column keeps faulting | `faults` + `svg` + `fold` | page cache warm: 4120 faults/s, 0 major (not a disk problem); cache dropped: major faults appear and are named, `{sum get x}` on main | work.q cold.q out.txt faults*.raw faults*.svg faults*.folded |
| 10 | A publisher stalls on a slow subscriber | `ipc` | 61 of 122 sends on fd 4 hit a full buffer (`@eagain[4, tx]`), with 0 EOF and 0 errors, so the link stays healthy | cons.q pub.q out.txt |
| 11 | Who connects, over what, and who ends each link | `conns`, `clients`, `ipc` | a `kill -9`'d client reads `died h6 lived 2495710 us`, the server's own `hclose` reads `hclose`, eight one-shots live 25 to 61 us; `clients` and `ipc` give each link its own row and peer, also when a link reuses a handle, closes itself, follows an HTTP request or opened before the attach; an L without the probes refuses `conns` | srv.q d.q p.q k.q v.q b.q a.q a2.q bq.q q2.q out.txt |

Every recipe in ltrace 0.3.1 is covered: top, evals, clients, calls, bangs, errors, heap, files,
decodes, pool, locks, ipc, faults, tsa, cpu (+ `ltrace svg`, `ltrace fold`), off (+ svg, fold). Faults
also has svg and fold. Case 11 covers 0.4.0's `conns` and the link columns it gives `clients` and
`ipc`.

## How it was produced

- **Host**: a Linux test host: Oxide Virtual Turin-like Processor (Zen 5), 16 cores, 62 GB, Linux
  6.8.0-151-generic. Everything was pinned to **cpus 0-7** with `taskset -c 0-7`: each L, each client, and
  ltrace/bpftrace itself. Each L ran under `ulimit -v 4000000` with `-s 8`; L reports 7 pool slots and
  `.z.nw` 4.
- **Date**: 2026-12-14, 00:18-00:25 UTC.
- **L binary**: `l`, L lv4-beta-20261214-1, the Linux release binary built for this CPU, sha256
  `2c97f80bf986673071694697a07853b56cb214c152e24aff33e214dcaf646f56`.
- **ltrace**: v0.3.1, `./ltrace`, sha256
  `4509d0e6018c789a858effc8937b8c1711c1cf8ceec474c9abe9aa0a842ac95b`. `ltrace setup --check`: 8/9 pass, plus
  one warning (no L running at check time), `sched` PASS.
- **bpftrace**: v0.27.1, the AppImage `ltrace setup` installs (put `bpftrace` first on PATH). The command was `sudo env PATH=$PATH ./ltrace PID RECIPE SEC`.
- Each workload ran in its own directory `<nn>_<case>/` with a listener on 8301-8360, started
  with `exec` so `$!` is the L pid. Each capture lasted 6-15 s, after which that exact pid was killed. No
  listener was left on 8300-8399.
- **Shared box**: another workload ran on the same cpus 0-7 during the captures. The
  numbers are good for showing the shape of each problem. They are not benchmark timings.
- **Case 11** was captured later, 2026-12-14, with ltrace v0.4.0 built from source, an L development
  build that carries the conn probes (no release has them yet) and, for the refusal, a development
  build of the release line without them: parts 1, 4 and 7 on another Linux test host (AMD EPYC
  9454, 48 cores, cpus 16-23, 07:02-07:06 UTC), the rest on the host above (cpus 0-7, 07:26-07:31
  UTC). Listeners on 8330-8349, each killed after its part. `cmd.txt` has the commands.
- Each case directory's `NOTE.md` says what the capture shows and which line tells the story.