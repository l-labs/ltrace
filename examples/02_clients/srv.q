/ 02 server: fast quotes, plus one audited call that blocks 65 ms
system"S 7"
-1"PID ",string .z.i;
px:100000?1.0
quote:{px x}
auditedQuote:{system"sleep 0.065";quote x}
.z.pg:{value x}
