/ a.q PORT: link A of the handle-reuse case (run with L_UDS=0: tcp): 1 MB of random bytes to the server (they do
/ not compress), a heavy eval, hclose
p:"J"$first .z.x;h:hopen p;h({count x};`byte$1000000?256);h"do[300;sum til 100000]";hclose h;exit 0
