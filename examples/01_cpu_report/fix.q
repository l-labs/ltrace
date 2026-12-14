/ 01 after the fix: meanMove runs once per report
system"S 7"
-1"PID ",string .z.i;
px:4000000?1.0
meanMove:{avg log 1+x}
riskReport:{sum (1+til 40)*meanMove px}      / hoisted: one call per report
.z.ts:{rpt::riskReport[]}
system"t 60"
