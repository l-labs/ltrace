/ 08a seven pool slots, one huge item: peach waits for the straggler
system"S 7"
-1"PID ",string .z.i;
sizes:80,6#4                              / 7 shards: one 20x the others
scoreBucket:{s:0f;do[x;s+:sum sqrt 1.0*til 1000000];s}
runShards:{scoreBucket peach sizes}
.z.ts:{r::runShards[]}
system"t 10"
/ fix: sizes:7#16 (about the same total, even split)
