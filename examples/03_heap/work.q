/ 03 memory grows after every batch: saveBatch keeps every batch it builds
system"S 7"
-1"PID ",string .z.i;
saved:()
n:0
makeMarks:{x?1.0}
saveBatch:{saved::saved,enlist makeMarks x}     / the leak: keeps them all
report:{-1"batches ",(string count saved)," used/heap MB ",-3!floor .Q.w[][`used`heap]%1e6}
ingest:{n+:1;if[300>count saved;saveBatch $[0=n mod 4;300000;100000]];if[0=n mod 20;report[]]}
.z.ts:{ingest[]}
system"t 250"
/ fix: saveBatch:{latest::makeMarks x}
