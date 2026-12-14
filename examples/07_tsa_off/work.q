/ 07 low CPU, missed SLA: the tick waits on an external fetch
system"S 7"
-1"PID ",string .z.i;
scoreLocal:{sum sqrt 1.0*til x}           / the only on-CPU work
fetchRisk:{system"sleep 0.12";`ok}        / blocks 120 ms on a child
enrichTick:{v:scoreLocal 2000000;r:fetchRisk[];(v;r)}
.z.ts:{lastEnrich::enrichTick[]}
system"t 200"
