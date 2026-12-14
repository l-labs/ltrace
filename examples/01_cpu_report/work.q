/ 01 which q function burns the CPU: a risk report re-runs one calculation 40x
system"S 7"
-1"PID ",string .z.i;
px:4000000?1.0                              / one market-move vector, unchanged
meanMove:{avg log 1+x}                      / the expensive step
bookRisk:{x*meanMove px}                    / per book: recomputes meanMove
riskReport:{sum bookRisk each 1+til 40}     / 40 books -> 40 meanMove calls
.z.ts:{rpt::riskReport[]}
system"t 60"
/ fix: riskReport:{sum (1+til 40)*meanMove px}
