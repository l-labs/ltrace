Shows `errors`: a job that "succeeds" (work.log: `in 1200 out 800` every time) raises and traps 1600 errors a second.
The story line is `ERR 'badqty in {runImport[]};runImport;importLots;safeQty;readQty`, with `@errors[badqty, ...readQty]: 12400` in 8 s.
The probe fires before `@[readQty;x;{0N}]` traps the error, so data the job drops shows up without a log change.
