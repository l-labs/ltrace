Shows `heap`: memory grows at about 7 MB/s, every growth in the same q stack.
The story line is `@grown_kb_by_qstack[{ingest[]};ingest;saveBatch;makeMarks]: 100960` (of `@total_kb: 107200` in 15 s). By kind it splits small 45760 / large 61440 KB; the large blocks are the 300000-float batches every 4th tick.
work.log shows `.Q.w` used tracking heap (37/38 -> 110/111 MB), so this is retained data (`saved::saved,...`), not churn.
