Shows `clients` then `evals` on the server: by request count, the client that sends the most is not the one holding the server.
The story line is `sync h6  58 evals  3944 ms  99%  max 70 ms  auditedQuote 7` against `sync h5  1160 evals  1 ms  0%`. `evals` then prints `SLOW 67 ms sync h6 auditedQuote 7` lines and a bimodal latency histogram (901 evals at 0 us, 48 in [64K,128K) us).
cli.log names the handles (`fast=h5 slow=h6`).
