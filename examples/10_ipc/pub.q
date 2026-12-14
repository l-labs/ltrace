/ 10 publisher: 16 x 512 KB async frames per tick, no flush; holds at 64 MB queued
system"S 7"
-1"PID ",string .z.i;
blob:65536?1.0
h:hopen 8310
k:0
queued:{sum value .z.W}
pushTicks:{if[64e6>queued[];do[16;neg[h](`tick;blob)]]}
.z.ts:{pushTicks[];k+:1;if[0=k mod 20;-1"queued bytes ",string queued[]]}
system"t 250"
