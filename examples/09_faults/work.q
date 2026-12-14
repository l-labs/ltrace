/ 09 a mapped column keeps faulting: each tick maps the column afresh
system"S 7"
-1"PID ",string .z.i;
D:(first system"pwd"),"/db"
(hsym`$D,"/quotes/") set ([]px:10000000?1.0);   / 80 MB float column
p:hsym`$D,"/quotes/px"
scanPrice:{sum get x}                            / map + touch every page
.z.ts:{.Q.gc[];tot::scanPrice p}
system"t 300"
/ fix: prices:get p; scanPrice:{sum x}; .z.ts:{tot::scanPrice prices}
