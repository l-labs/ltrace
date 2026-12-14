Shows `files`: each `\l` of a 3-partition HDB (1.5e6 rows) costs 13-18 ms, and the hidden `warm.q` inside the db directory is almost all of it.
The story lines are `LOAD d2 13.3 ms incl 13.3 ms self warm.q` / `LOAD d1 14.9 ms incl 1.5 ms self .../hdb`. The session totals are `@load_self_us[warm.q]: 210919` of `@load_incl_us[.../hdb]: 235582` (90%).
The 128 file reads are 8-512 us each (9.6 ms in all, 7.4 ms of it on pool workers), so storage is not the problem.
