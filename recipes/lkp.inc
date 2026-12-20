// L_LO..L_HI: unread here, but naming it has ltrace refuse an L whose image span it cannot read
usdt:L_BIN:l:heap__grow
/arg0 > 0 && arg2 == 1/   // a large block grown: held from here, by its addr
{ if (arg4 == 0) { printf("leak: this L's heap__grow carries no addr (a build before lv4-beta-20261220-1): it cannot pair; trace an lv4-beta-20261220-1 or later L\n"); exit(); }
  @out[arg4] = ((uint64)arg0, (uint64)0, nsecs, tid, str(arg3), "", ""); }
usdt:L_BIN:l:heap__grow
/arg0 < 0/   // given back at the addr its growth named (a moved regrow: old out, new in)
{ delete(@out[arg4]); }
