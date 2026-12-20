/ 04 logging a result size decodes a compressed column
system"S 7"
-1"PID ",string .z.i;
venues:.Q.zip 1000000?`XNYS`XNAS`BATS`ARCX     / 1e6 syms, stored compressed
-1"comp/stored/raw ",-3!.Q.comp`venues;
wireSize:{count -8!x}                           / serialises: decodes all 1e6
rowCount:{count x}                              / reads the count: no decode
.z.ts:{ws::wireSize venues;rc::rowCount venues}
system"t 100"
