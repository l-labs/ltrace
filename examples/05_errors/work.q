/ 05 an import that succeeds but loses rows: trapped errors become nulls
-1"PID ",string .z.i;
rows:raze 200#enlist("25";"10";"x9";"80";"4?";"15")   / 1200 rows, 400 bad
readQty:{if[not all x in .Q.n;'"badqty"];"J"$x}
safeQty:{@[readQty;x;{0N}]}                           / trap -> null
importLots:{v:safeQty each x;v where not null v}      / nulls dropped
n:0
runImport:{r::importLots rows;n+:1;if[0=n mod 20;-1"in ",(string count rows)," out ",string count r]}
.z.ts:{runImport[]}
system"t 250"
