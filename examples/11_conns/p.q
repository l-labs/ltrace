/ p.q PORT: a uds link opened before the tracer attaches; evals on it after, then hclose
p:"J"$first .z.x;`L_RING setenv enlist"0";h:hopen p;
system"sleep 4";do[20;h"sum til 1000"];system"sleep 2";hclose h;exit 0
