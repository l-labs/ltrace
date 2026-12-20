/ d.q PORT: the dialler: waits for its own tracer, then one link per transport (tcp, uds, shm), five tcp
/ one-shots and three same-host ones, closes uds and shm, then tcp after a pause, and stays up for its tracer
p:"J"$first .z.x;system"sleep 3";
`L_UDS setenv enlist"0";t:hopen p;`L_UDS setenv enlist"1";
`L_RING setenv enlist"0";u:hopen p;`L_RING setenv "20";
s:hopen p;
do[3;t"1+1";u"1+1";s"1+1"];
`L_UDS setenv enlist"0";do[5;(`$":localhost:",string p)"1+1"];`L_UDS setenv enlist"1";
do[3;(`$":localhost:",string p)"1+1"];
hclose u;hclose s;system"sleep 0.5";hclose t;
system"sleep 6";exit 0
