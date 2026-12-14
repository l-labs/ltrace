/ 02 client: two handles; hFast sends 20 quotes per wave, hSlow one audited call
hFast:hopen 8302
hSlow:hopen 8302
-1"PID ",(string .z.i)," fast=h",(string hFast".z.w")," slow=h",string hSlow".z.w";
sendWave:{do[20;hFast"quote 7"];hSlow"auditedQuote 7"}
.z.ts:{sendWave[]}
system"t 200"
