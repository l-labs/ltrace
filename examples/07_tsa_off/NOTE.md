Shows `tsa` then `off` (+ svg/fold): every 200 ms tick takes 123 ms, yet the main thread is on CPU 2% of the time.
In `tsa`, each tick prints `SLOW 123 ms: poll 98% (tick)` and the main row is `run 2 idle 37 poll 59`, followed by the hint `largest (idle aside): poll; ... or off for a system command`.
In `off.svg`/`off.folded`, 4.38 s of the main thread's blocked time is `poll` under `{lastEnrich::enrichTick[]};{v:scoreLocal ...};{system"sleep 0.12" `ok}` (do_sys_poll in the kernel). `scoreLocal`, which a CPU profile would blame, does not appear.
