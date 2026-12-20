/ b.q PORT: a busy client for clients and ipc: sync evals over tcp and over the same-host ring for 6 s
p:"J"$first .z.x;`L_UDS setenv enlist"0";t:hopen p;`L_UDS setenv enlist"1";s:hopen p;
st:.z.p;while[.z.p<st+0D00:00:06;t"sum til 100000";s"sum til 100000";t"count string til 1000"];
hclose t;hclose s;exit 0
