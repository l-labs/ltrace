/ a2.q PORT: link A (run with L_UDS=0: tcp) opened before the tracer attaches: 20 evals after it, then hclose
p:"J"$first .z.x;h:hopen p;system"sleep 4";do[20;h"sum til 1000"];hclose h;exit 0
