Shows `conns` (new in 0.4.0) and the link columns it gives `clients` and `ipc`, on an L that carries
the conn probes, then the same commands on an L that does not. Parts ran on two hosts (see `cmd.txt`).

- **Server, `conns`.** Every way a link starts and ends, one line each: the tcp link of `k.q`,
  killed with `kill -9` (`CLOSE 127.0.0.1:58816 tcp in died h6 lived 2495710 us`); the shm link
  the server closes itself (`v.q` asks it to `hclose .z.w`: `hclose h7 lived 184 us`); a uds link
  opened before the attach (`died h5 (opened before attach)`, side `?`, never timed); and `d.q`'s
  three links and eight one-shots, which the server sees as plain accepted links that die. The
  stop table keys the accepted tcp links by address: seven links from `127.0.0.1`, all `died`,
  the shortest 83 us.
- **Dialler, `conns`.** The same links from `d.q`'s end: side `out`, the server's address and
  port, `one-shot` on each `` (`:localhost:8330)"1+1" `` (five over tcp, three over uds), and
  `hclose` on the links it closed. The one-shots lived 25 to 61 us each.
- **`clients`.** A row per link, `PEER` and `TR` beside its handle: `h6 127.0.0.1:41226 tcp`
  holds 94% of the busy time and `h7 unix:2823638 shm` 5%. Handle 5 carries two links: the uds link
  opened before the attach (`unix:2823423`, 20 evals, named at its close), then `d.q`'s tcp link
  (`127.0.0.1:41240`, 3 evals), each in its own row.
- **`ipc`.** The links section at stop names each link's peer and the socket bytes it moved while
  open (`b.q`'s tcp link `h7`: 3.3 MB in, 0.53 MB out); a shm link shows its socket's wakeup bytes
  (`h8`: 16479 B out, 16545 B in) and says its frames pass a shared memory ring. Bytes no open link
  owned are on unnamed `?` rows, one per stretch between links: each login before its open (25 B
  out, 32 B in) and `h5`, the tcp link `q2.q` opened before the attach and kept open past the stop
  (800 B out, 4400 B in). The uds link opened before the attach (`h6`) shows its own `rx 1920 B`.
  For every handle the rows add up to `@bytes`.
- **Handle reuse.** A sends 1 MB on `h5` and closes; B gets `h5` and sends one small eval. `ipc`
  shows A's link `rx 1000296 B` and B's `rx 16 B` on separate rows (each login its own `?` row),
  and `clients` gives A's heavy eval and B's `1` separate rows.
- **A self-closing eval.** `v.q` asks the server to `hclose .z.w`; the eval closes its own link,
  and `clients` keeps it on that link (`async h5 127.0.0.1:50952 tcp ... hclose .z.w`), not on B,
  which then reuses `h5`.
- **HTTP, then IPC, on one handle.** An HTTP GET on `h5`, then an IPC client on `h5`: the HTTP
  request and reply and the client's own login (118 B in, 1296 B out) are one `?` row; the
  client's link shows only its own 16 B each way.
- **A link opened before the attach, then HTTP, then B, on one handle.** A, already open on `h5`,
  sends 20 requests and closes: its row is named at its close and holds only its bytes (`rx 1920
  B`); the HTTP GET and B's login go to a fresh `?` row, B's link to its own. In `clients` the
  HTTP eval is an `http` row with no peer, A's 20 evals stay on A, B's on B.
- **RDMA.** This host grants RDMA queue pairs: with `L_RDMA` unset a tcp dial is upgraded, and
  `conns` reads transport `rdma`.
- **No conn probes.** `conns` is refused before attaching (`conns needs an L build with the
  conn__open probe`, rc 1); `clients` and `ipc` run as in 0.3.1, without the columns.
