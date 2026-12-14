/ 08b workers making NEW symbols contend on the symbol table
system"S 7"
-1"PID ",string .z.i;
gen:0
internTags:{count `$"ord_",/:string x+til 10000}    / 10000 new syms per call
addAccounts:{sum internTags peach x+10000*til 8}
.z.ts:{if[gen<120;r::addAccounts gen*80000;gen+:1]} / cap: 9.6e6 symbols
system"t 100"
/ fix: addAccounts 0 every tick (existing symbols: lookups, no inserts)
