//! support: one file about a running L with everything that a helper needs to
//! find a fault from afar. Each part stands alone; no password goes in (mask).
use super::*; use crate::{card, mask::Mask};                                    // rd, er, out, tc; /proc; passwords
use std::collections::BTreeMap; use std::fmt::Write as _;                       // sums by key; text put together
use std::io::{BufRead, BufReader, Write};                                       // records in; the file out
use std::os::unix::fs::{OpenOptionsExt, fchown};                                // mode 0600; the owner behind sudo
use std::sync::{atomic::{AtomicI32, Ordering::Relaxed}, mpsc};                  // the signal seen; the reader's channel
use std::{process::Stdio, time::{Duration, Instant}};                           // pipes; the time box
pub const BT: S = include_str!("../recipes/support.bt");                        // the program, in blocks
const CPU: S = include_str!("../recipes/support_cpu.bt");                       // the sampler beside it
const WHY: S = include_str!("../recipes/why.inc");                              // why a column was decoded: L's names
const TOP: usize = 60;                                                          // rows in a table
const LIM: i64 = 20_000;                                                        // events a second: above it, the run stops
const EVN: i64 = 9_000;                                                         // ns an event costs L: a query its two probes, 8 to 9 us
const MAP: i64 = 4096;                                                          // keys that a map of bpftrace holds
const PART: usize = 1 << 19;                                                    // bytes of one part, at most
const SPEC: [(S, S); 21] = [                                                    // the form of each record: n a number,
 ("B", "n"), ("S", "n"), ("T", "n"), ("E", "nnn"),                              // t a text
 ("A", "nnnn"), ("F", "tnnnttnn"), ("Q", "ttnnnn"), ("X", "tttt"),              // F: a slow call; X: an error's first
 ("R", "tttn"), ("M", "nnn"), ("G", "tnnnn"), ("D", "tnttnnn"),                 // R, Q, G, D: tables of sums
 ("I", "ntnnnn"), ("P", "nnnnn"), ("L", "ttnnnn"), ("O", "ttnnnt"),             // I: files; O, C: links as they come
 ("C", "ttnnnn"), ("K", "nnnnn"), ("Z", "n"), ("N", "tn"),                      // Z: L's end; N: keys in a map
 ("U", "ntttttttntn")];                                                         // U: samples of the CPU
const KIND: [S; 6] = ["sync", "async", "script", "console", "http", "timer"];   // eval__done's kinds
const LINK: [S; 4] = ["tcp", "unix", "shm", "rdma"];                            // conn__open's transports
const END: [S; 3] = ["hclose", "one-shot", "other side closed"];                // conn__close's reasons
const ANS: [S; 19] = ["ok", "L_ARG", "L_TYPE", "L_RANGE", "L_MISSING",          // l_status, by number, as in l.h
 "L_UNSUPPORTED", "L_COPY", "L_AGAIN", "L_TIMEOUT", "L_CLOSED", "L_THREAD",     // (1 to 10)
 "L_BUSY", "L_IO", "L_REMOTE", "L_ENGINE", "L_LIMIT", "L_CALLBACK",             // L_REMOTE: the server
 "L_OVERLAP", "L_INCOMPLETE"];                                                  // answered with an error
const SDK: [S; 16] = ["start", "stop", "open", "close", "eval", "call",         // sdk__call's kinds, in order
 "send", "recv", "dumps", "loads", "read", "write", "pfor", "plugin",           // of docs/PROBES.md 10.24
 "bind", "boot"]; type Row = (String, [i64; 3]);                                // a row: text; sum, count, maximum
pub type Rec1 = (char, Vec<String>);                                            // one record: its tag, its fields
pub type Sect = (S, S, card::Txt, S);                                           // title, its probes, text, state
static SIG: AtomicI32 = AtomicI32::new(0);                                      // the signal that ended the run
extern "C" fn hit(s: i32) { SIG.store(s, Relaxed); }                            // all that a signal does here
#[allow(unsafe_code)] unsafe extern "C" {                                       // the one unsafe block of ltrace: std can
 safe fn signal(s: i32, h: extern "C" fn(i32)) -> usize;                        // neither catch a signal nor send one but
 safe fn kill(p: i32, s: i32) -> i32; }                                         // KILL. safe: numbers in, no memory touched
pub fn rec1(b: &[u8]) -> Option<Rec1> {                                         // one record from the tracer's bytes
 let s = String::from_utf8_lossy(b);                                            // L cuts by bytes: a letter may be broken
 let mut f = s.split_once('\x1e')?.1.split('\x1f'); let t = f.next()?;          // behind bpftrace's own lines
 let k = SPEC.iter().find(|k| k.0 == t)?.1;                                     // a tag we know
 let f: Vec<String> = f.map(Into::into).collect();                              // its fields
 let ok = f.len() == k.len() && f.iter().zip(k.chars()).all(|(v, k)| k          // as many as it has,
  == 't' || v.parse::<i64>().is_ok());                                          // numbers where they belong
 ok.then(|| (t.chars().next().unwrap_or(' '), f)) }                             // else it is dropped, and counted
pub fn prog(ps: &P, btf: bool) -> (String, Vec<S>) {                            // the blocks whose probes this L has
 let (mut o, mut no) = (String::new(), vec![]);                                 // and the ones it lacks
 for b in BT.split("//#").skip(1) {                                             // each opens with its probes
  let (h, t) = b.split_once('\n').unwrap_or((b, ""));                           // on one line
  if h.split_whitespace().all(|p| ps.contains(p) || p == "BTF" && btf)          // BTF: the kernel's types
   { o += t; } else { no.push(h.trim()); } }                                    // named in the file
 let y: String = WHY.lines().enumerate().filter(|x| ps.contains(x.1))           // a decode's reason: the last probe
  .map(|(i, n)| format!(concat!("usdt:L_BIN:l:{} {{ @n = count(); ",            // of these on its thread
   "@why[tid] = {}; }}\n"), n, i + 1)).collect();                               // by number
 let y = if y.is_empty() { "BEGIN { @why[0] = 0; }\n".into() } else { y };      // an L without them: no reason
 (format!("{}{o}", BT.split("//#").next().unwrap_or("")).replace(               // the head, then the blocks
  "L_WHY\n", &y).replace("L_CPU", if btf {                                      // the CPU time of the thread
   "curtask->se.sum_exec_runtime" } else { "(uint64)0" }), no) }                // where the kernel tells
fn us(n: i64) -> String { if n < 10_000 { format!("{n} us") } else if n         // a time to read
 < 10_000_000 { format!("{} ms", n / 1000) } else { format!("{} s", n /         // in us, ms or s,
   1_000_000) } }                                                               // by its size
fn top(m: Vec<Row>, h: [S; 4]) -> (String, S) {                                 // a table, largest first
 let mut v = m; v.sort_by(|a, b| b.1[0].cmp(&a.1[0]).then(a.0.cmp(&b.0)));      // the same order each time
 let cut = if v.len() > TOP { "the largest 60 rows" } else { "" };              // said in the contents
 let mut o = format!("{:>12} {:>9} {:>11}  {}\n", h[0], h[1], h[2], h[3]);      // its head
 for (k, r) in v.iter().take(TOP) {                                             // its rows
  let _ = writeln!(o, "{:>12} {:>9} {:>11}  {k}", r[0], r[1], r[2]); }          // numbers first: a text is long
 if v.is_empty() { o = "none seen\n".into(); } (o, cut) }                       // nothing happened
pub fn body(rs: &[Rec1], cs: &[Rec1], m: &mut Mask, ns: i64) -> Vec<Sect> {     // the parts from the tracers
 let n = |f: &[String], i: usize| f[i].parse::<i64>().unwrap_or(0);             // a number
 let at = |l: &[S], i: i64| *l.get(i as usize).unwrap_or(&"?");                 // its name
 let sel = |r: &'_ [Rec1], t| r.iter().filter(move |r| r.0 == t)                // the records of a tag
  .map(|r| r.1.clone()).collect::<Vec<_>>();                                    // their fields
 let of = |t| sel(rs, t); let whole = |r: &[Rec1], t: char, c: S| {             // did all rows arrive?
  let z = sel(r, 'N').iter().find(|f| f[0].starts_with(t)).map_or(0, |f| n(f,   // z: the keys that the
   1)); if z >= MAP {                                                           // map held at the end
   "4096 different ones or more; new ones after that are not counted" }         // at 4096 keys the map is full
  else if (sel(r, t).len() as i64) < z { "not whole: the tracer lost rows" }    // fewer rows than keys: lost
   else { c } };                                                                // else the table's own note
 let tq = |m: &mut Mask, t: &str, h: &str| { let t = m.head(t, 127); if         // a query: a number and its length;
  h.is_empty() { t } else { format!("{t}, begins with {}", m.text(h)) } };      // of a list or HTTP its head too
 let mut ev = String::new(); for f in of('E') { let _ = writeln!(ev,            // by kind: how many,
  "{}: {} in all, longest {}", at(&KIND, n(&f, 0)), us(n(&f, 1) / 1000),        // their sum and
  us(n(&f, 2) / 1000)); }                                                       // the longest one
 let r = of('Q').iter().map(|f| (format!("{:<8}{}", at(&KIND, n(f, 2)), tq(m,   // a row for each kind and
   &f[0], &f[1])),                                                              // text of the evals
  [n(f, 4) / 1000, n(f, 3), n(f, 5) / 1000])).collect(); let (t, c) = top(r,    // sum, count and longest, in us
   ["US IN ALL",                                                                // the column heads:
 "COUNT", "LONGEST US", "KIND    TEXT: ***LENGTH#NUMBER, 127 most"]); ev += &t; // L cuts a text at 127 bytes
 let c1 = whole(rs, 'Q', c); let mut v = of('F'); v.sort_by_key(|f| -n(f, 1));  // slow calls, the longest first
 let mut sl = String::from("5 ms and longer, the slowest first; UTC\n");        // three of each text are shown,
 let mut sn: BTreeMap<String, (i64, i64)> = BTreeMap::new();                    // the others counted
 for f in &v { let h = if n(f, 6) > 0 { "" } else { &f[4] };                    // a whole text needs no head
  let t = tq(m, &f[5], h);                                                      // the number is the one above
  let e = sn.entry(t.clone()).or_default(); *e = (e.0 + 1, n(f, 1));            // the shortest comes last
  if e.0 > 3 || sn.len() > 200 { continue; }                                    // 200 texts
  let k = if n(f, 6) > 0 { format!(", {} characters", n(f, 6)) } else {         // how long the text is
   String::new() }; let _ = writeln!(sl, concat!("{}  {}, on the CPU ",         // one entry: when, how long,
    "{}, {} from handle {}{}\n    {}"), f[0], us(n(f, 1)), us(n(f, 7)),         // how much of it on the CPU,
    at(&KIND, n(f, 2)), n(f, 3), k, t); }                                       // what kind, from whom, the text
 let sc = if v.len() > 4999 { "the first 5000 calls, 200 texts at most" }       // support.bt stops at 5000;
  else if sn.len() > 200 { "the slowest 200 texts" } else { "" };               // no silent cut
 for (t, (k, u)) in &sn { if *k > 3 { let _ = writeln!(sl,                      // and as often again
  "{} more like it, down to {}: {t}", k - 3, us(*u)); } }                       // each text once
 if v.is_empty() { sl += "none seen\n"; } let mut er = String::new(); let xs =  // none slow: say so; then the
   of('X');                                                                     // X records, the errors:
 for f in xs.iter().take(200) { let d = f[3].is_empty(); let _ = writeln!(er,   // 200 at most, each with
  "{}  '{}\n    stack: {}\n    query: {}", f[0], m.error(&f[1]),                // its time and message,
   m.stack(&f[2]),                                                              // its q stack and its query
   if d { "none running".into() } else { m.head(&f[3], 127) }); }               // (a login has no query)
 let r = of('R').iter().map(|f| (format!("'{} in {}", m.error(&f[0]),           // then errors counted by
   m.stack(&f[1])),                                                             // message and stack
  [n(f, 3), 0, 0])).collect(); let (t, c) = top(r,                              // 
   ["COUNT", "-", "-",                                                          // only the count is a figure
   "ERROR, STACK (outermost first)"]); er += &t; let c2 = whole(rs, 'R', c);    // did all R rows arrive?
 let c2 = if c2.is_empty() && xs.len() > 200 {                                  // of the X records 200 are shown,
  "the first 200, then all of them counted" } else { c2 };                      // no silent cut
 let mut me = String::new(); for f in of('M').iter().filter(|f| n(f, 0) > 0) {  // the heap, from M records
   let _ = writeln!(me,                                                         // that have a size:
  "heap now {} MB, highest {} MB, given back {} MB", n(f, 0) >> 20, n(f, 1) >>  // one line each, in MB:
   20, n(f, 2) >> 20); }                                                        // now, highest, given back
 let r = of('G').iter().map(|f| (m.stack(&f[0]), [n(f, 3) >>                    // growth of the heap by q
   10, n(f, 2), n(f, 4)                                                         // stack: KB, count and the
  >> 10])).collect(); let (t, c) = top(r, ["KB GROWN", "COUNT", "LARGEST KB",   // largest one, bytes to KB
   "STACK (outermost first)"]);                                                 // the head of the table
 me += &t; let c3 = whole(rs, 'G', c);                                          // add it; were all rows there?
 let r = of('D').iter().map(|f| { let x = n(f, 1);                              // decodes: x is values << 16, type << 9,
  let y = WHY.lines().nth(((x & 255) - 1).max(0) as usize).unwrap_or("?");      // whole column 256, reason
  (format!("{}, type {}{}, {} values; reason {}; in {}; query {}",              // what, why, for whom
   f[0].trim_end_matches('b'),                                                  // the codec's name, its width in bits
   x >> 9 & 127, if x & 256 > 0 { ", WHOLE COLUMN" } else { "" }, x >> 16,      // a whole column costs most
   if x & 255 > 0 { y } else { "not given" }, m.stack(&f[2]),                   // the last reason before it
    m.head(&f[3], 127)),                                                        // the q stack, the query
   [n(f, 6) / 1000, n(f, 4), n(f, 5)]) }).collect();                            // time, count, values
 let (de, c) = top(r, ["US", "COUNT", "VALUES",                                 // the dearest decodes come
  "CODEC, REASON, STACK, QUERY"]); let c4 = whole(rs, 'D', c); let r =          // first; then the files:
    of('I').iter().map(|f| (format!(                                            // the I records, one a path
  "{}{} {}", if n(f, 2) > 0 { "FAILED, or a message of it: " }                  // an error in a replay
  else { "" }, if n(f, 0) == 1 { "load"                                         // counts too
   } else { "read" }, m.path(&f[1])),                                           // load or read, the path
  [n(f, 4) / 1000, n(f, 3), n(f, 5) / 1000])).collect(); let (re, c) = top(r,   // time, count and longest
   ["US", "COUNT", "LONGEST US", "PATH"]); let c5 = whole(rs, 'I', c); let r =  // of each path; then the
    of('P').iter().map(|f| (format!(                                            // work of the pool, by
  "{} ({}% busy)", n(f, 0), n(f, 2) * 100 / ns.max(1)), [n(f, 2) / 1000, n(f,   // slot: how busy each one is;
   1), n(f, 3)])).collect(); let (po, c6) = top(r, ["US", "CHUNKS", "VALUES",   // is the load even over
   "SLOT (0: the main thread)"]); let r = of('L').iter()                        // the slots?
  .map(|f| (format!("{} in {}", f[0], m.stack(&f[1])), [n(f,                    // locks: time waited by lock
   4) / 1000, n(f, 3),                                                          // and q stack, with the
   n(f, 5) / 1000])).collect(); let (lo, c7) = top(r, ["US WAITED", "WAITS",    // count and the longest wait
    "LONGEST US", "LOCK, STACK"]);                                              // in us, and the heads
 let mut li = String::new(); let r = of('A').iter().map(|f|                     // li: the links; first the
   (format!("handle {}, {}", n(f, 0), at(&KIND,                                 // time each client took:
  n(f, 1))), [n(f, 3) / 1000, n(f, 2), 0])).collect(); li += &top(r,            // one row for each handle
   ["US IN ALL", "COUNT", "-",                                                  // and kind, with its count;
   "CLIENT (0: L itself)"]).0; let lk: Vec<Rec1> = rs.iter().filter(|r|         // then the records of links
    "OC".contains(r.0)).cloned()                                                // opened (O) and closed (C)
  .collect(); let z = of('N').iter().find(|f| f[0] == "O").map_or(0, |f| n(f,   // how many L reported
   1)) as usize; let c8 = if lk.len() < z.min(LINKS.0) {                        // and how many came;
   "not whole: the tracer lost rows" } else if z > LINKS.0 { LINKS.1 }          // fewer: rows were lost;
   else { "" };                                                                 // or more than are shown
 if lk.len() < z { let _ = writeln!(li, "{} of {z} rows", lk.len()); }          // how much is missing
   for (t, f) in &lk {                                                          // one line for each record;
  let _ = if *t == 'O' { writeln!(li, "{} opened {} {} handle {}, {}{}",        // an open: when, the peer's facts,
   f[0], m.text(&f[1]),                                                         // (its address is a text),
    at(&LINK, n(f, 3)), n(f, 2), if n(f, 4) & 1 == 1 { "by L" } else { "to L"   // transport, handle, which side
     }, if f[5].is_empty() { "" } else { ", with a user" }) }                   // opened, and whether a user is named
   else { writeln!(li, "{} closed {} {} handle {}: {}, after {}", f[0],         // a close: when, the peer,
    m.text(&f[1]), at(&LINK, n(f, 3)),                                          // the transport, the handle,
    n(f, 2), at(&END, n(f, 4)), us(n(f, 5))) }; } let r =                       // why and after how long
     of('K').iter().map(|f| (format!("{}, answer {}",                           // then L's library calls
  at(&SDK, n(f, 0) & 255), at(&ANS, n(f, 1))), [n(f, 3) / 1000, n(f, 2),        // L's library: the call,
   n(f, 4) / 1000])).collect(); let (sd, c9)                                    // its status by name
  = top(r, ["US", "COUNT", "LONGEST US", "CALL OF THE L LIBRARY, ITS STATUS"]); // the table of those calls
   let mut w = BTreeMap::new();                                                 // w: CPU samples by stack
 let mut ip = BTreeMap::new(); let mut tot = 0; for f in sel(cs, 'U') { let mut // ip: samples by address
   q: Vec<&String> = f[1..8].iter()                                             // the q frames of a sample,
   .filter(|s| !s.is_empty()).collect(); q.reverse(); let q: Vec<String> =      // no empty ones, outermost first,
    q.iter().map(|s| if s.starts_with(['(', '[']) { m.frame(s) } else { m       // each by its number (the sampler
     .head(s, 47) }).collect(); let k = f[9].lines()                            // sends texts, no names); then the
   .map(|s| s.trim().split('+').next().unwrap_or("")).filter(|s|                // kernel's function names,
    !s.is_empty()).collect::<Vec<_>>().join(" < "); let k = m.know(&k);         // without their offsets
  let c = n(&f, 10); tot += c; *w.entry(format!("{}{}{}", if n(&f, 0) == 0 {    // count it under who ran
   "main: " } else { "pool: " },                                                // (0: the main thread),
   q.join(" ; "), if k.is_empty() { String::new() } else {                      // which q functions and
    format!(" | kernel: {k}") })).or_insert(0) += c;                            // which kernel functions;
  if n(&f, 8) > 0 { *ip.entry(n(&f, 8)).or_insert(0) += c; } } let f = |b:      // by address too; f: map to rows,
   BTreeMap<String, i64>| b.into_iter()                                         // each with its count
  .map(|(k, c)| (k, [c, c * 100 / tot.max(1), 0])).collect::<Vec<_>>(); let (t, // and its share in percent
   c) = top(f(w), ["SAMPLES", "%",                                              // the table of the stacks,
   "-", "THREAD, Q FUNCTIONS (outermost first; 48 bytes each), KERNEL"]); let   // and its column heads
    mut cp = format!(                                                           // cp: the text of the cpu part:
  concat!("{tot} samples, each about 10 ms of one thread\n{t}\naddresses in ",  // the total, at 10 ms a
   "user code (section addresses names their file)\n"), tot = tot, t = t);      // sample, and that table; then
 cp += &top(f(ip.into_iter().map(|(a, c)| (format!("{a:#x}"), c)).collect()),   // addresses in user code
   ["SAMPLES", "%", "-", "ADDRESS"]).0;                                         // with their counts
 let c10 = whole(cs, 'U', c); vec![("evals", "eval__start eval__done", Ok(ev),  // the parts, in the order
   c1), ("slow calls",                                                          // of the file; each has
  "eval__start eval__done", Ok(sl), sc), ("errors", "error", Ok(er), c2),       // its title, its probes,
   ("cpu", "", Ok(cp), c10), ("memory",                                         // its text and a note
  "heap__grow", Ok(me), c3), ("decodes", "decode__start decode__done", Ok(de),  // on whether it is whole;
   c4), ("reads",                                                               // the probes also tell
  "read__done load__done", Ok(re), c5), ("pool", "task__done", Ok(po), c6),     // state() when this L
   ("locks", "lock__wait__done",                                                // lacks them, so that the part
  Ok(lo), c7), ("links", "conn__open conn__close", Ok(li), c8), ("library",     // is marked as not collected;
   "sdk__call__start sdk__call__done", Ok(sd), c9)] }                           // L's library comes last
fn trace(c: &mut Command, sec: u64) -> Res<(Vec<Rec1>, i64, S, String)> {       // run the tracer to an end
 let mut ch = er(c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(          // in a group of its own, so Ctrl-C
  Stdio::piped()).process_group(0).spawn(), "cannot run bpftrace")?;            // reaches ltrace alone
 let (tx, rx) = mpsc::channel(); let po = ch.stdout.take().ok_or("no pipe")?;   // records
 let pe = ch.stderr.take().ok_or("no pipe")?; let e = std::thread::spawn(move   // another thread keeps
   || BufReader::new(pe).lines().map_while(Result::ok).take(200)                // its complaints: lost events,
  .collect::<Vec<_>>());                                                        // errors; 200 lines at most
 std::thread::spawn(move || BufReader::new(po).split(0x1d).flatten()            // a reader, so that the loop
  .try_for_each(|b| tx.send(b)));                                               // below never waits long
 let (mut rs, mut bad, mut last, mut why) = (vec![], 0, 0, "");                 // records, dropped, count, end
 let (mut t0, mut end, mut up) = (Instant::now(), None::<Instant>, false);      // the box starts when it is attached
 let int = |w| { kill(ch.id() as i32, 2); (w, Some(Instant::now())) }; loop {   // INT: END blocks print
  match rx.recv_timeout(Duration::from_millis(100)) { Ok(b) => match rec1(&b) { // ten looks a second
    Some((t, f)) => { let v = f[0].parse().unwrap_or(0);                        // a good record
     if t == 'S' && !up { (t0, up) = (Instant::now(), true); }                  // attached: now it counts
     if t == 'S' && v - last > LIM && end.is_none() {                           // too much for L
      (why, end) = int("stopped: more than 20000 events in a second"); }        // so it ends by itself
     if t == 'S' { last = v; } rs.push((t, f)); }                               // kept
    None if b.iter().all(u8::is_ascii_whitespace) => {} None => bad += 1, },    // not one: counted
   Err(mpsc::RecvTimeoutError::Disconnected) => break, Err(_) => {} }           // the tracer is gone
  if let Some(e) = end {                                                        // told to end
   if e.elapsed().as_secs() > 15 { kill(-(ch.id() as i32), 9); }                // and doesn't
  } else if SIG.load(Relaxed) != 0 {                                            // Ctrl-C, a closed terminal
   (why, end) = int("ended early by a signal"); }                               // the file is still written
  else if t0.elapsed().as_secs() >= if up { sec } else { 60 } {                 // a minute to attach
   (why, end) = int("time was up"); } } er(ch.wait(), "bpftrace")?;             // no child stays
 let e = e.join().unwrap_or_default().join("\n"); if rs.is_empty() {            // it never started: why?
  return Err(format!("the tracer did not start: {}", if e.is_empty() {          // its own words are for the screen
   "sudo ./ltrace setup --check" }                                              // (they can quote a path)
   else { eprintln!("{e}"); "see what it said on the screen" })); }             // check the setup
 Ok((rs, bad, why, e)) }                                                        // records, lost ones, the end, its words
const LINKS: (usize, S) = (3999, "the first 3999");                             // link rows: support.bt, @cn < 4000
pub fn save(who: &str) -> Res<(File, String)> {                                 // a new file here, for its owner alone
 signal(25, hit); let t = out(Command::new("date").args(["-u",                  // 25: a file over ulimit -f is an
   "+%Y%m%dT%H%M%SZ"]))                                                         // error, no silent death; now
  .ok_or("date failed")?;                                                       // in the name
 let n = format!("ltrace-support-{who}-{}.txt", t.trim());                      // no file is written over
 let f = er(File::options().write(true).create_new(true).mode(0o600)            // it takes its name now: no file and
  .open(&n), &n)?;                                                              // no link there is replaced; 0600
 let id = |k| std::env::var(k).ok().and_then(|v| v.parse().ok());               // under sudo the file is
 if let (Some(u), Some(g)) = (id("SUDO_UID"), id("SUDO_GID")) {                 // the caller's
  undo(er(fchown(&f, Some(u), Some(g)), &n), &f, &n)?; } Ok((f, n)) }           // not root's
fn same(f: &File, n: &str) -> bool { match (f.metadata(),                       // is the file of this name
 fs::symlink_metadata(n)) { (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(),   // still ours? else another
  b.ino()), _ => false } }                                                      // put one there, or a link
fn undo<T>(r: Res<T>, f: &File, n: &str) -> Res<T> { if r.is_err()              // an error: no empty or half
 && same(f, n) { let _ = fs::remove_file(n); } r }                              // file stays; another's does
const SAY: S = concat!("THIS FILE HOLDS NUMBERS ABOUT YOUR L AND YOUR ",        // the first lines
 "MACHINE, AND THE NAMES OF YOUR\nFUNCTIONS, WHATEVER THEY NAME. Read it ",     // of the file
 "before you send it.\nltrace has sent it nowhere.\nIt holds no query, ",       // and the last ones
 "string, symbol, setting, file, host or user name: each is\n***LENGTH",        // on the terminal: no more
 "#NUMBER, and the same text has the same number.\n");                          // than is true
fn state(p: &Sect, no: &[S]) -> String { match &p.2 {                           // a part's word in the contents
 _ if no.contains(&p.1) => "not collected: no such probe here".into(),          // an older L, or a client of it
 Err(e) => format!("NOT READ: {}", e.lines().next().unwrap_or("")),             // why not
 Ok(s) if s.len() > PART => "cut at 512 KB".into(),                             // no silent cut
 Ok(_) => if p.3.is_empty() { "complete" } else { p.3 }.into() } }              // else what its table says
fn find(v: &[Sect], gone: bool, ev: i64) -> String {                            // what stands out, for a quick look:
 let part = |p| v.iter().find(|s| s.0 == p).and_then(|s| s.2.as_ref().ok())     // rules of thumb, no verdict
  .map_or("", String::as_str); let row = |p, h| part(p).lines()                 // the first row below the
  .skip_while(move |l| !l.trim_start().starts_with(h)).nth(1)                   // head h of a table
  .filter(|l| *l != "none seen"); let mut o = vec![];                           // if there is one
 let mut say = |p: &str, t: &str| o.push(format!("  {t}  [{p}]\n"));            // each with its part
 if gone { let l = part("output").lines().last().unwrap_or("nothing");          // L ended:
  say("output", &format!("L ended. The last it printed: {l}")); }               // its last words
 let main = |p| part(p).lines().take_while(|l| !l.starts_with("  threads:"))    // the main thread's row, twice
  .collect::<Vec<_>>();                                                         // at the same place
 let (a, b) = (main("threads, start"), main("threads, end")); let q: Vec<_> =   // in the same q function
  a.iter().filter(|l| l.starts_with("  q: ") && !l.contains("no stack"))        // (an idle L
  .collect(); if a == b && ev == 0 && !q.is_empty() { say("threads, sockets",   // has none)
   &format!("L did nothing else: {}, in {}", a[0].split(", kernel").next()      // a hang: what it waits
    .unwrap_or(""), q[q.len() - 1].trim())); }                                  // for, and who asked
 if let Some(l) = row("errors", "COUNT") { say("errors", &format!(              // the most frequent
  "error, times: {}", l.split_whitespace().collect::<Vec<_>>().join(" "))); }   // error
 let mut f = ""; for l in part("logs").lines() {                                // each log:
  if !l.starts_with(' ') { f = l; }                                             // its name
  if l.starts_with("  BREAKS") { say("logs", &format!("{f}{l}")); }             // where it breaks,
  if l.contains(" x, first message ") && !f.is_empty() { say("logs",            // its rarest form
   &format!("{f}: a form that is rare: {}", l.trim())); f = ""; } }             // of message
 for (p, h, t) in [("memory", "KB GROWN", "heap grew most, KB, times"),         // then the first row of
  ("library", "US", "most time in the L library, us, times, longest"),          // each of these tables:
  ("evals", "US IN ALL", "most time, us, times, longest"),                      // what to call it, under
  ("decodes", "US", "most decoding, us, times, values"),                        // which part, and the head
  ("locks", "US WAITED", "longest wait for a lock, us, times, longest")] {      // that its table has
  if let Some(l) = row(p, h) { say(p, &format!("{t}: {}", l.split_whitespace()  // the row, its blanks squeezed,
   .collect::<Vec<_>>().join(" "))); } }                                        // on one line
 if o.is_empty() { return "\n".into(); } format!(                               // nothing to say
  "\nwhat stands out (the parts below hold the proof)\n{}", o.concat()) }       // else above the contents
pub fn write(mut f: File, name: &str, head: &str, ss: &[Sect], no: &[S],        // the file: what it is, the
 m: &Mask) -> Res { let mut o = format!(concat!("ltrace support file, ",        // warning, the run, the
  "ltrace {}\n{}\n{}\ncontents\n"), env!("CARGO_PKG_VERSION"), SAY, head);      // contents, the parts
 for p in ss { let n = p.2.as_ref().map_or(0, |s| s.lines().count());           // one line a part
  let _ = writeln!(o, " {:<14} {n:>5} lines  {}", p.0, state(p, no)); }         // its lines, its state
 for p in ss { let mut s = match &p.2 {                                         // then each of them
   _ if no.contains(&p.1) => "not collected\n".into(), Ok(s) => s.clone(),      // whole,
   Err(e) => format!("not read: {e}\n") };                                      // or its reason
  if s.len() > PART { s.truncate(s.as_bytes()[..PART].iter()                    // cut after the last whole
   .rposition(|b| *b == b'\n').unwrap_or(0));                                   // line that fits
   s += "\n(cut here)\n"; } let _ = write!(o, "\n== {}\n{s}", p.0); }           // the cut is seen
 let o: String = m.line(&o).chars().map(|c| if c.is_control() &&                // EVERY line goes through the gate; a terminal's codes
  !"\n\t".contains(c) { '?' } else { c }).collect();                            // go
 undo(er(f.write_all(o.as_bytes()), name), &f, name)?; if !same(&f, name) {     // in one piece; a full disk
  return Err(format!("{name}: moved or replaced before it was written")); }     // no name of a file that isn't ours
 eprintln!("\n{SAY}"); let _ = writeln!(std::io::stdout(), "{name}"); Ok(()) }  // the warning, the name
pub fn folder(d: &str) -> Res {                                                 // an L that is gone or won't start
 let d = er(fs::canonicalize(d), d)?.display().to_string();                     // its folder
 let ((f, name), mut m) = (save("folder")?, Mask::default());                   // the file is made here
 let l = card::logs(&card::folder_logs(&d), &mut m);                            // where a log breaks
 let h = format!("about the folder {}, without a tracer\n", m.path(&d));        // no probe, no L
let v = [("logs", "", l, ""), ("crash files", "", card::crash(&d, &mut m), ""), // what it left
  ("kernel", "", card::kernel(0, &mut m), ""), ("host", "", card::host(&mut m), // who killed it
  ""), ("largest", "", card::big(0, &mut m), ""), ("folder", "",                // the files, last: many
  card::folder(&d, &mut m), "")]; write(f, &name, &h, &v, &[], &m) }            // nothing was traced
type Ran = Res<(Vec<Rec1>, i64, S, String)>;                                    // records, dropped, end, complaints
fn watch(pid: u32, x: &str, ps: &P, pg: &str, sec: u32, cpu: bool)              // both tracers side by side
 -> (Ran, Ran) { let bt = match find_bt().and_then(|b| old(ps).map(|_| b.0)) {  // an old L, no tracer:
  Ok(b) => b, Err(e) => return (Err(e.clone()), Err(e)) };                      // the rest is still written
 let (id, root) = (pid.to_string(), fr(x, pid).unwrap_or(0).to_string());       // L, its frames
 let go = |a: &[&str], p: &str| { let mut c = tc(&bt, Some(sec + 90));          // a box around the box
  c.args(["--no-warnings", "-B", "line"]).args(a).args(["-e", p]);              // a record at once
  trace(&mut c, sec.into()) };                                                  // to its end
 let sp = inc(CPU, ps).replace("L_PID", &id).replace("L_FRAMES", &root);        // the sampler's program
 std::thread::scope(|s| { let h = cpu.then(|| s.spawn(|| go(&[], &sp)));        // it takes no -p
  let t = go(&["-p", &id], pg); (t, h.map_or(Err("left out: nocpu".into()),     // L's probes do
   |h| h.join().unwrap_or(Err("the sampler failed".into())))) }) }              // both are done
pub fn run(pid: u32, x: &str, ps: &P, sec: u32, cpu: bool) -> Res {             // watch L, write the file
 let ((f, name), mut m) = (save(&pid.to_string())?, Mask::default());           // first: may we write here?

 for s in [1, 2, 15] { signal(s, hit); }                                        // from now on it is finished
 let d = format!("/proc/{pid}"); let born = card::stat(&d, 19);                 // this process, not the next
 let root = fr(x, pid).unwrap_or(0);                                            // with this number
 let pr = card::process(pid, x, ps.len(), &mut m);                              // what L takes with it if it
 let t0 = card::threads(pid, root, &mut m); let ou = card::outs(pid);           // ends is read before
 let exe = fs::read_link(format!("{d}/exe")).unwrap_or_default().display()      // the image of L
  .to_string(); let cwd = fs::read_link(format!("{d}/cwd")).map(|c| c.display() // the tracer starts
  .to_string());                                                                // in its directory
 let ar = card::args(pid); let mut lg = card::open_logs(pid);                   // its arguments, its logs
 let map = rd(&format!("{d}/maps")).unwrap_or_default();                        // its code
 let (nm, fl, a) = (card::named(pid, &ar, &mut m), card::files(pid, &mut m),    // its files
  card::numbers(pid)); eprintln!(concat!("ltrace: support on L {} for {}s; ",   // the counters, last
   "Ctrl-C ends it early"), pid, sec);                                          // before the run
 let (pg, no) = prog(ps, Path::new("/sys/kernel/btf/vmlinux").exists());        // what this L and this
 let pg = pg.replace("L_BIN", x).replace("L_PID", &pid.to_string());            // kernel have
 let (tr, cs) = watch(pid, x, ps, &pg, sec, cpu); let b = card::numbers(pid);   // the run
 let gone = card::stat(&d, 19) != born; let none = (vec![], 0, "", "".into());  // is it still there?
 let (rs, bad, why, said) = tr.as_ref().unwrap_or(&none);                       // L's probes
 let (cr, _, _, ce) = cs.as_ref().unwrap_or(&none);                             // the samples
 let num = |t, i: usize| rs.iter().rev().find(|r| r.0 == t)                     // the last number of a tag
  .and_then(|r| r.1[i].parse::<i64>().ok()); let done = num('T', 0).is_some();  // T: the tracer's own end
 let ns = 1_000_000_000 * rs.iter().filter(|r| r.0 == 'S').count() as i64;      // S: a second with all probes on
 let ev = num('T', 0).or(num('S', 0)).unwrap_or(0);                             // events in all
 let mut hd = format!(concat!("L {}, traced for {}.{} s: {}\n",                 // the run in a few lines
   "events: {}, about {} ms of L's time in all\n",                              // what it cost
   "records dropped, bad form: {}\n"), pid, ns / 1_000_000_000, ns              // and lost
   / 100_000_000 % 10, if gone { "L ENDED while it was watched" }               // the end
   else if tr.is_err() { "not traced" } else if why.is_empty() {                // in words
   "the tracer ended by itself" } else { why }, ev, ev * EVN / 1_000_000, bad); // the sums
 if let Some(c) = num('Z', 0) { let _ = writeln!(hd, "{}", if c & 127 > 0 {     // how L ended
  format!("L was ended by signal {}", c & 127) } else {                         // 11 a crash, 9 a kill
  format!("L ended with exit code {}", c >> 8 & 255) }); }                      // its own exit
 for (w, e) in [("tracer", said), ("sampler", ce)] { for l in e.lines()         // lost events stand here;
  .take(10) { eprintln!("{l}"); let _ = writeln!(hd, "the {w} said: {}", if l   // its own words are for
   .ends_with(" events") && l.contains("ost ") { let n: String = l.chars()      // the screen, in the file
    .filter(char::is_ascii_digit).collect(); format!("lost {n} events") }       // each is a text;
   else { m.text(l) }); } }                                                     // ten lines are enough
 let mut mv = String::from("            BEFORE              AFTER\n");          // the counters
 for (p, q) in a.iter().zip(&b) { let _ = writeln!(mv, "{:>18} {:>18}  {}",     // side by side
  p.1, if gone { "not read".into() } else { q.1.to_string() }, p.0); }          // L is gone: no zeros
 let mut bs = body(rs, cr, &mut m, ns);                                         // the tables
 for s in &mut bs { let c = s.0 == "cpu"; if let Err(e) = if c { &cs }          // a tracer that didn't run
  else { &tr } { s.2 = Err(e.clone()); } else if !c && !done                    // says why in each part;
  && s.0 != "slow calls" { s.3 = "not whole: the tracer was cut off"; } }       // sums come at the end only
 let fr_: BTreeSet<String> = rs.iter().filter(|r| r.0 == 'I'                    // files that L couldn't read
  && r.1[2] != "0").take(100).map(|r| card::place(pid, &cwd, r.1[1]             // as L finds them
   .trim_start_matches(':'))).collect();                                        // once each
 let fr_: Vec<String> = fr_.into_iter().collect();                              // in order
 lg.extend(fr_.iter().chain(&ar).cloned()); lg.sort(); lg.dedup();              // a log among them is walked
 let fd = if fr_.is_empty() { "none\n".into() } else {                          // who has them
  card::named(pid, &fr_, &mut m) };                                             // and since when
 let mut v: Vec<Sect> = vec![("process", "", pr, ""), ("counters", "", Ok(mv),  // who, how much
   ""), ("threads, start", "", t0, ""), ("threads, end", "",                    // a hang looks the same
   card::threads(pid, root, &mut m), "")]; v.extend(bs);                        // at both times
 let (st, en) = ("as it was at the start", "as it was at the end");             // a size may differ
 v.extend([("failed reads", "read__done load__done", Ok(fd), en),               // the files
  ("arguments", "", Ok(nm), st), ("logs", "", card::logs(&lg, &mut m), en),     // where a log breaks
  ("sockets", "", if gone { Err("the process is gone".into()) } else {          // who is at the other end
   card::socks(pid, &mut m) }, en), ("files", "", fl, st),                      // who else has a file
  ("crash files", "", er(cwd, "its working directory").and_then(|c|             // what a crash left
   card::crash(&c, &mut m)), ""), ("output", "", card::output(ou, &mut m),      // L's last words
   en), ("kernel", "", card::kernel(pid, &mut m), ""),                          // the kernel's
  ("host", "", card::host(&mut m), ""), ("largest", "",                         // the machine
   card::big(pid, &mut m), ""),                                                 // and what fills it
  ("addresses", "", Ok(map.lines().filter(|l| l.contains("r-xp")).map(|l| {     // whose code an address is:
   let mut w = l.split_whitespace(); let (a, b) = w.next().unwrap_or("")        // from, to, the place in
    .split_once('-').unwrap_or(("", "")); let o = w.nth(1).unwrap_or("");       // its file, and whose
   format!("0x{a} 0x{b} 0x{o} {}\n", match w.nth(2) { None => "no file".into(), // file: L's own image
    Some(f) if x.ends_with(f) || exe == f => "L".to_string(), Some(f) => m      // is named, any other
    .path(f) }) }).collect()), "")]);                                           // is a path
 hd += &find(&v, gone, ev); write(f, &name, &hd, &v, &no, &m) }                 // the file
