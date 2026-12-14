/ 06 loading a small HDB is slow: a warm-up script inside the db dir
system"S 7"
-1"PID ",string .z.i;
D:(first system"pwd"),"/hdb"
mkDay:{trade::([]sym:500000?`AAPL`MSFT`NVDA;px:500000?100.0;sz:100*500000?50);
  .Q.dpft[hsym`$D;x;`sym;`trade]}
mkDay each 2026.01.01+til 3;
(hsym`$D,"/warm.q")0:enlist"do[25;warmRes:select sum px by date from trade where sz<2500]";
reloadHdb:{system"l ",D}
.z.ts:{reloadHdb[]}
system"t 600"
