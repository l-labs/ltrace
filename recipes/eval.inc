usdt:L_BIN:l:eval__start { $d = @ed[tid] + 1; @ed[tid] = $d; @et[tid, $d] = str(arg0, 64); }
usdt:L_BIN:l:eval__done
/@ed[tid] > 0/
{ $d = @ed[tid]; $x = delete(@et, (tid, $d)); @ed[tid] = $d - 1; }
