uprobe:libc:mmap
/arg0 == 0 && arg1 >= 1048576 && (arg3 & 0x23) == 0x22/   // no hint, private anonymous (0x20|0x02, not shared)
{
  $ra = *(uint64*)uptr(reg("sp"));   // at entry: the caller's return address, the C site
  if ($ra >= L_LO && $ra < L_HI) { @mn[tid] = arg1; @ra[tid] = $ra - L_LO; }
}
uretprobe:libc:mmap
/@mn[tid]/
{
  if ((int64)retval != -1) {   // MAP_FAILED: nothing taken
    L_WALK
    @out[retval] = (@mn[tid], @ra[tid], nsecs, tid, $q0, $q1, $q2); @last[tid] = retval;
  }
  delete(@mn[tid]); delete(@ra[tid]);
}
uprobe:libc:munmap
{
  if (has_key(@out, arg0)) {   // a block L mapped: all of it back, or its head (the rest stays held)
    $o = @out[arg0]; delete(@out[arg0]);
    if (arg1 < $o.0) { @out[arg0 + arg1] = ($o.0 - arg1, $o.1, $o.2, $o.3, $o.4, $o.5, $o.6); }
  } else if (has_key(@last, tid)) {   // its tail, as L trims a chunk it just mapped: what stays is held
    $b = @last[tid];
    if (has_key(@out, $b)) { $o = @out[$b];
      if (arg0 > $b && arg0 < $b + $o.0) { @out[$b] = (arg0 - $b, $o.1, $o.2, $o.3, $o.4, $o.5, $o.6); } }
    delete(@last[tid]);   // one trim per map: a later munmap of this thread is not this block's tail
  }
}
uprobe:libc:mremap
/has_key(@out, arg0)/
{ @mv[tid] = arg0; @mvn[tid] = arg2; }   // a held block regrown: it moves to the new address and size
uretprobe:libc:mremap
/has_key(@mv, tid)/
{
  if ((int64)retval != -1 && has_key(@out, @mv[tid])) {
    $o = @out[@mv[tid]]; delete(@out[@mv[tid]]);
    @out[retval] = (@mvn[tid], $o.1, $o.2, $o.3, $o.4, $o.5, $o.6);
  }
  delete(@mv[tid]); delete(@mvn[tid]);
}
