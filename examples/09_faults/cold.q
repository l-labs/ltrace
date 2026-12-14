/ 09b the same scan with the file dropped from the page cache: major faults
system"S 7"
-1"PID ",string .z.i;
D:(first system"pwd"),"/db"
p:hsym`$D,"/quotes/px"                           / written by work.q
f:D,"/quotes/px"
dropCache:{system"dd if=",f," iflag=nocache count=0 status=none"}
scanPrice:{sum get x}
.z.ts:{.Q.gc[];dropCache[];tot::scanPrice p}
system"t 1000"
