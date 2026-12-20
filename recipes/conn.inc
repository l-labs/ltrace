// conn.inc - the link names clients and ipc print, pasted where a recipe
// says L_CONN? when the L carries conn__open and conn__close, and nothing
// when it does not (the recipe then runs as 0.3.1 did, without them).
// Work on a handle goes to its current bucket [handle, @gen[h]]: the open
// link's while one is open, else an unnamed bucket ("?": a login before its
// open, HTTP, a refused login, a link opened before attach). An open takes
// a fresh number; a close names the current bucket (its link's own, or for
// a link opened before attach the unnamed bucket that collected its work)
// and moves the handle on to a fresh unnamed one, so no named bucket is
// ever reused and a reused handle starts a new row. Per key: @peer, the
// other end (a.b.c.d:port over tcp and rdma, unix:PID over uds and shm),
// @tr, its transport (0 tcp, 1 uds, 2 shm, 3 rdma), @op, 1 while open. The
// recipe types @peer, @tr, @trn, @gen and @op and sets @cx = 0 in its
// BEGIN; here @cx = 1 says the columns are live.
BEGIN { @cx = 1; @trn[0] = "tcp"; @trn[1] = "uds"; @trn[2] = "shm"; @trn[3] = "rdma"; }
usdt:L_BIN:l:conn__open
{
  $h = (int64)arg1; $g = @gen[$h] + 1; @gen[$h] = $g;
  @peer[$h, $g] = str(arg0, 32); @tr[$h, $g] = (int64)arg2; @op[$h, $g] = 1;
}
usdt:L_BIN:l:conn__close
{
  $h = (int64)arg2; $g = @gen[$h]; @gen[$h] = $g + 1;   // name the current bucket, then a fresh unnamed one
  @peer[$h, $g] = str(arg0, 32); @tr[$h, $g] = (int64)arg3; @op[$h, $g] = 0;
}
