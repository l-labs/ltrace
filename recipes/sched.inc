// sched.inc - the probe blocks tsa and off share, pasted where a recipe says
// L_SCHED; ltrace's -p holds every block to the traced L's threads. A
// thread's time is cut at its switches: on CPU it runs; off CPU it first
// waits in the run queue (the kernel's own count, sched_info.run_delay, read
// on both sides of the gap: no wakeup is traced), then is blocked, in the
// class named at switch-out from an L lock wait, the syscall in flight, or
// the task state. Classes: 0 run, 1 runq, 2 idle (a parked worker, a worker's
// yield in its spin, main in select with no eval open, a console read),
// 3 lock (L's, or a futex wait), 4 poll (a socket call, or select/poll inside
// an eval: a client's reply or a system command's pipe), 5 file, 6 fault
// (blocked in no syscall: a page fault, or the memory map's lock, which a
// probe's own trap also takes), 7 child (wait4), 8 sleep, 9 other (stopped
// or traced too). A worker parks with a futex wait for the value 2; a C
// library mutex waits the same way, so a worker blocked on one (not one of
// L's probed locks) reads as idle. Syscall numbers are x86-64's. A thread's
// first gap after attach is not counted (its start is unseen), and an eval
// begun before attach is not seen open. This text ends inside the switch-in
// action: the recipe goes on with $r (queued ns), $b (blocked ns) and $c
// (its class), then closes the action.
BEGIN { @cn[0] = "run"; @cn[1] = "runq"; @cn[2] = "idle"; @cn[3] = "lock"; @cn[4] = "poll"; @cn[5] = "file";
  @cn[6] = "fault"; @cn[7] = "child"; @cn[8] = "sleep"; @cn[9] = "other"; @t0 = (int64)nsecs; }
tracepoint:raw_syscalls:sys_enter
{
  $i = args.id; $c = 9;
  if ($i == 202) { $c = ((args.args[1] & 0x7f) == 0 && args.args[2] == 2 && tid != pid) ? 2 : 3; }   // a worker parks: wait for 2
  else if ($i == 7 || $i == 23 || $i == 232 || $i == 270 || $i == 271 || $i == 281) {
    $c = (tid == pid && @ed[tid] == 0) ? 2 : 4;   // main's event loop waits for a client: idle; inside an eval: poll
  }
  else if ($i == 0 && args.args[0] == 0) { $c = 2; }
  else if (($i >= 42 && $i <= 47) || $i == 288) { $c = 4; }
  else if ($i <= 3 || ($i >= 17 && $i <= 20) || $i == 26 || $i == 74 || $i == 75 || $i == 257 || $i == 295 || $i == 296) {
    $c = 5;
  }
  else if ($i == 24 && tid != pid) { $c = 10; }   // a worker yields in its spin: idle, though runnable
  else if ($i == 61) { $c = 7; } else if ($i == 35 || $i == 230) { $c = 8; }
  @sc[tid] = $c;
}
tracepoint:raw_syscalls:sys_exit { $x = delete(@sc, tid); }
usdt:L_BIN:l:lock__wait__start { @lk[tid] = str(arg0, 8); }
usdt:L_BIN:l:lock__wait__done { $x = delete(@lk, tid); }
usdt:L_BIN:l:eval__start
{
  $d = @ed[tid] + 1; @ed[tid] = $d;
  if (tid == pid && $d == 1) {   // main's top-level eval opens: close the run so far, outside it
    $n = (int64)nsecs; if (@in[tid] > 0) { $v = $n - @in[tid]; @ns[tid, 0] += $v; @iv[0, 0] += $v; }
    @in[tid] = $n; @eo = 1; for ($i : 0..10) { @ev[$i] = 0; }   // reset here: clear() runs later, in bpftrace
  }
}
usdt:L_BIN:l:eval__done
/@ed[tid] > 0/
{
  $d = @ed[tid]; @ed[tid] = $d - 1;
  if (tid == pid && $d == 1) {   // it closes: its run so far is the eval's; a slow one prints its split
    $n = (int64)nsecs; if (@in[tid] > 0) { $v = $n - @in[tid]; @ns[tid, 0] += $v; @iv[0, 0] += $v; @ev[0] += $v; }
    @in[tid] = $n; @eo = 0;
    if (arg1 > 50000000) {
      @sl = @sl + 1;
      if (@sl <= 20) {
        printf("%s  SLOW %ld ms:", strftime("%H:%M:%S", nsecs), (uint64)arg1 / 1000000);
        for ($i : 0..10) { $p = (uint64)@ev[$i] * 100 / (uint64)arg1; if ($p > 0) { printf(" %s %ld%%", @cn[$i], $p); } }
        printf("  %s\n", str(arg0, 60));
      }
    }
  }
}
tracepoint:sched:sched_switch
{
  $n = (int64)nsecs; $ro = tid == pid ? 0 : 1;
  if (@in[tid] > 0) { $v = $n - @in[tid]; @ns[tid, 0] += $v; @iv[$ro, 0] += $v; if (tid == pid && @eo) { @ev[0] += $v; } }
  @out[tid] = $n; @rd[tid] = (int64)curtask->sched_info.run_delay; @in[tid] = 0;
  $q = (args.prev_state & 0x7f) == 0;   // R or preempted: runnable (S, D, stopped, traced are not)
  @cls[tid] = $q ? ((has_key(@sc, tid) && @sc[tid] == 10) ? 10 : 1) : (has_key(@lk, tid) ? 3 :
              (has_key(@sc, tid) ? @sc[tid] : ((args.prev_state & 2) ? 6 : 9)));   // else lock, syscall, D
  if (tid != pid) { @pt[tid] = 1; }
}
kprobe:finish_task_switch*
{
  $n = (int64)nsecs; $ro = tid == pid ? 0 : 1; $o = @out[tid]; @in[tid] = $n;
  $d = $o > 0 ? $n - $o : 0; $r = (int64)curtask->sched_info.run_delay - @rd[tid];
  $r = $r < 0 ? 0 : ($r > $d ? $d : $r); $b = $d - $r; $c = @cls[tid];
  if ($c == 10) { $c = 2; $b = $d; $r = 0; }   // a yield: the whole gap is idle, queued or not
  if ($o > 0) {
    @ns[tid, 1] += $r; @iv[$ro, 1] += $r; @ns[tid, $c] += $b; @iv[$ro, $c] += $b; $x = delete(@out, tid);
    if (tid == pid && @eo) { @ev[1] += $r; @ev[$c] += $b; }
  }
