//! card: what /proc, /sys and L's own files say, without a tracer. Each part
//! stands alone: what can't be read says why, and the rest goes on.
use super::*; use crate::mask::Mask;                                            // rd, er, out, secs, sec; the masking
use std::{collections::{BTreeMap, HashMap}, fmt::Write as _};                   // groups; text put together
use std::{io::Read, time::Instant};                                             // a crash file; a long log
pub type Txt = Res<String>; type Ino = (u64, u64);                              // a part, or why there is none a file: device, inode
pub fn key(p: &str, k: &str) -> i64 {                                           // the number behind k in a file of /proc
 rd(p).and_then(|s| s.lines().find_map(|l| l.strip_prefix(k)?                   // the line that begins with k
  .split_whitespace().next()?.parse().ok())).unwrap_or(0) }                     // its first word; 0: none
pub fn stat(p: &str, i: usize) -> i64 {                                         // field i of a stat file, from the
 rd(&format!("{p}/stat")).and_then(|s| s.rsplit_once(") ")?.1                   // state on: a name may hold blanks
  .split_whitespace().nth(i)?.parse().ok()).unwrap_or(0) }                      // 11, 12: CPU ticks; 19: its start
fn one(p: &str) -> String {                                                     // a short file as one line
 rd(p).map_or("?".into(), |s| s.trim().replace('\n', " | ")) }                  // ?: not there
pub fn ls(p: &str) -> Vec<String> {                                             // the names in a directory, sorted
 let mut v: Vec<String> = fs::read_dir(p).into_iter().flatten()                 // numbers by their value
  .flatten().map(|e| e.file_name().to_string_lossy().into()).collect();         // none: an empty list
 v.sort_by_key(|s| (s.parse::<u64>().unwrap_or(0), s.clone())); v }             // (threads, handles)
fn cg(p: u32) -> Vec<String> {                                                  // the control groups of p, from its own
 let s = rd(&format!("/proc/{p}/cgroup")).unwrap_or_default();                  // up to the root
 let mut g = s.lines().find_map(|l| l.strip_prefix("0::"))                      // version 2
  .unwrap_or("").to_string(); let mut v = vec![];                               // (version 1 has no such line)
 while g.len() > 1 { v.push(format!("/sys/fs/cgroup{g}"));                      // each level can hold a limit
  g.truncate(g.rfind('/').unwrap_or(0)); } v }                                  // one up
pub fn host(m: &mut Mask) -> Txt { let mut o = String::new(); let w = &mut o;   // the machine one line a fact
 for (n, p) in [("kernel", "/proc/sys/kernel/osrelease"),                       // each name with the file that has it
  ("clock source",                                                              // the clock source sets what
   "/sys/devices/system/clocksource/clocksource0/current_clocksource"),         // a read of .z.p costs
  ("governor", "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),        // powersave is slow
  ("up for, idle s", "/proc/uptime"), ("load", "/proc/loadavg"),                // how long up, how busy
  ("huge pages", "/sys/kernel/mm/transparent_hugepage/enabled"),                // memory settings
  ("overcommit", "/proc/sys/vm/overcommit_memory"),                             // 2: mmap can fail early
  ("max mappings", "/proc/sys/vm/max_map_count"),                               // an HDB needs many
  ("swappiness", "/proc/sys/vm/swappiness"),                                    // how fast it swaps
  ("listen backlog", "/proc/sys/net/core/somaxconn"),                           // refused links
  ("pressure cpu", "/proc/pressure/cpu"),                                       // time all programs wait for a cpu
  ("pressure memory", "/proc/pressure/memory"),                                 // the same for memory
  ("pressure io", "/proc/pressure/io")] {                                       // and for a disk
  let _ = writeln!(w, "{n}: {}", m.know(&one(p))); }                            // in this order; the kernel wrote it
 let _ = writeln!(w, "system: {}", m.know(&rd("/etc/os-release").and_then(|s| s // the distribution
  .lines().find_map(|l| Some(l.strip_prefix("PRETTY_NAME=")?.trim_matches('"')  // by its pretty name,
   .to_string()))).unwrap_or("?".into())));                                     // without quotes; ? if none
 for c in ["lscpu", "lsblk -dbo KNAME,SIZE,ROTA,SCHED"] {                       // CPUs with what they can, caches,
  let mut a = c.split(' '); let r = out(Command::new(a.next().unwrap_or(""))    // NUMA nodes; then the disks
   .args(a)).unwrap_or("  not here\n".into()); let _ = writeln!(w,              // as the system's tools say it,
   "{}:\n{}", m.know(c), m.know(&r)); }                                         // by its own names of them
 o += &m.know(&rd("/proc/meminfo").unwrap_or_default());                        // memory, whole
 for n in ls("/sys/devices/system/node").iter().filter(|n| n                    // and of each node its size, what is
  .starts_with("node")) { for l in rd(&format!(concat!("/sys/devices/system/",  // free and what is used: L may be
   "node/{}/meminfo"), n)).unwrap_or_default().lines().take(3) {                // bound to a full one
   o += &m.know(l); o += "\n"; } } Ok(o) }                                      // three lines a node
pub fn big(me: u32, k: &mut Mask) -> Txt {                                      // who else holds memory
 let mut v: Vec<_> = ls("/proc").iter().filter_map(|p| p.parse::<u32>()         // every process
  .ok()).map(|p| (key(&format!("/proc/{p}/status"), "VmRSS:") >> 10, p))        // MB of each
  .filter(|x| x.0 > 0).collect(); v.sort(); v.reverse();                        // the largest first
 let mut o = String::from("       MB      PID  PROGRAM\n");                     // the head of the table
 for (m, p) in v.iter().take(10) { let _ = writeln!(o, "{m:>9} {p:>8}  {}{}",   // one row each for the ten largest,
  k.text(&one(&format!("/proc/{p}/comm"))),                                     // its name is a text;
  if *p == me { " (this L)" } else { "" }); }                                   // this L marked
 Ok(o) }                                                                        // the table is done
const VARS: S = concat!("L_MMP L_NO_WAIT L_NT L_NW L_PYTHON L_RDMA L_RDMA_DEV", // the variables that change what
 " L_RDMA_GID L_RING L_UDS LHOME QINIT LD_LIBRARY_PATH ",                       // L does: its own,
 "LD_PRELOAD LD_AUDIT MALLOC_ARENA_MAX MALLOC_CONF OMP_NUM_THREADS ",           // the loader's, the allocator's,
 "PYTHONHOME PYTHONPATH VIRTUAL_ENV TZ");                                       // Python's
pub fn process(p: u32, x: &str, ps: usize, m: &mut Mask) -> Txt {               // L itself
 let d = format!("/proc/{p}"); let mut o = String::new();                       // one line a fact
 let w = &mut o; let ln = |f: &str| fs::read_link(format!("{d}/{f}"))           // a link of /proc
  .map_or_else(|e| e.to_string(), |s| s.display().to_string());                 // or why not
 let cl = er(fs::read(format!("{d}/cmdline")), "cmdline")?;                     // its arguments
 let a: Vec<String> = cl.split(|&c| c == 0).map(|a| { let a =                   // one by one:
  String::from_utf8_lossy(a); if a.len() == 2 && a.starts_with('-') &&          // an option of L's, one letter,
   "cCeglLopqrsStTuUwWzZ".contains(&a[1..]) { m.know(&a) } else { m             // stays; a file, a number, a word
   .text(&a) } }).collect(); let _ = writeln!(w, concat!("command line: {}\n",  // is a text
  "program: {}\nworking directory: {}"), a.join(" ").trim(), m.path(&ln(        // its program and directory
  "exe")), m.path(&ln("cwd"))); let up = one("/proc/uptime")                    // as paths
   .split('.').next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);         // up: seconds since boot
  let _ = writeln!(w,                                                           // then age, state, probes, build
   "running for: {} s\nstate: {}\nprobes: {ps}\nbuild id: {}",                  // the labels, one line each
  up - stat(&d, 19) / 100, m.know(&rd(&format!("{d}/status")).and_then(|s| s    // age from ticks; state R, S, D, T
   .lines().find_map(|l| Some(l.strip_prefix("State:")?.trim()                  // of the main thread
    .to_string()))).unwrap_or("?".into())), m.know(&bid(x)));                   // which build
 let _ = writeln!(w, "image: sha256 {}", m.know(out(Command::new("sha256sum")   // and which file
  .arg(x)).unwrap_or_default().split(' ').next().unwrap_or("?")));              // (a library: that one)
 for k in ["Uid:", "Threads:", "Cpus_allowed_list:", "Mems_allowed_list:",      // where it may run
  "NoNewPrivs:", "Seccomp:"] { let v = rd(&format!("{d}/status"))               // and what it may do
   .and_then(|s| s.lines().find_map(|l| Some(l.strip_prefix(k)?.trim()          // as the kernel
    .replace('\t', " ")))).unwrap_or("?".into());                               // writes it
  let _ = writeln!(w, "{} {}", m.know(k), m.know(&v)); }                        // one a line
 for v in er(fs::read(format!("{d}/environ")), "environ").unwrap_or_default()   // the variables L reads,
  .split(|&c| c == 0).map(String::from_utf8_lossy) { let (n, x) = v             // and no other: the rest is
  .split_once('=').unwrap_or((&v, "")); if VARS.split(' ').any(|k| k == n) {    // none of our business;
   let _ = writeln!(w, "variable {n}={}", m.text(x)); } }                       // its value is a text
 for l in rd(&format!("{d}/limits")).unwrap_or_default().lines()                // ulimit
  .filter(|l| ["Max open", "Max address", "Max locked", "Max stack",            // the ones that end a query
   "Max data", "Max processes", "Max core", "Max file size", "Max resident"]    // or L
   .iter().any(|k| l.starts_with(k))) { let _ = writeln!(w, "limit {}",         // soft, hard
    m.know(&l.split_whitespace().collect::<Vec<_>>().join(" "))); }             // without the padding
 let mut own = true; for g in cg(p) { let mut v = vec![]; for f in              // each group
   ["memory.max", "memory.high",                                                // above it
  "memory.current", "memory.peak", "memory.swap.max", "memory.events",          // kills are in events
  "cpu.max", "cpu.stat", "cpuset.cpus", "pids.max", "io.max"] {                 // throttling in cpu.stat
  if let Some(s) = rd(&format!("{g}/{f}")).filter(|s| !s.trim().is_empty()) {   // what is set
   v.push(format!("{f} {}", s.trim().replace('\n', ", "))); } }                 // on one line
  if own || v.iter().any(|x| (x.starts_with("memory.max") || x                  // L's own, and above it
   .starts_with("cpu.max")) && !x.contains(" max")) { let _ = writeln!(w,       // those that set a limit
    "group {}: {}", m.path(&g[14..]), m.know(&v.join("; "))); } own = false; }  // the figures are the kernel's
 let _ = writeln!(w, "mappings: {}", rd(&format!("{d}/maps"))                   // against max mappings:
  .unwrap_or_default().lines().count()); Ok(o) }                                // near it, mmap fails
fn bid(x: &str) -> String {                                                     // the build id of an image
 let f = || { let f = File::open(x).ok()?; secs(&f)?.1.chunks_exact(64)         // its note sections
  .filter(|s| r32(s, 4) == 7).map(|s| sec(&f, s)).find(|b| b.len() > 16         // of GNU, type 3
   && b[12..15] == *b"GNU" && r32(b, 8) == 3).map(|b| b[16..].iter()            // the id stands behind the name,
  .take(r32(&b, 4) as usize).map(|c| format!("{c:02x}")).collect::<String>())   // as many bytes as the note says,
   }; f().unwrap_or("none".into()) }                                            // in hex; "none" if not found
pub fn numbers(p: u32) -> Vec<(S, i64)> {                                       // what a run moves: before, after
 let d = format!("/proc/{p}"); let k = |f, n| key(&format!("{d}/{f}"), n);      // from two files
 [("resident KB", "VmRSS:"), ("peak KB", "VmHWM:"), ("swapped KB",              // memory
  "VmSwap:"), ("address space KB", "VmSize:"), ("threads", "Threads:"),         // mapped too
  ("waits, main thread", "voluntary_ctxt_switches:"),                           // it waited
  ("preempted, main thread", "nonvoluntary_ctxt_switches:")].iter()             // others had its CPU
  .map(|&(n, s)| (n, k("status", s))).chain([("read bytes", "read_bytes:"),     // from a disk
   ("written bytes", "write_bytes:"), ("read calls", "syscr:"),                 // and to it
   ("write calls", "syscw:")].iter().map(|&(n, s)| (n, k("io", s))))            // needs root
  .chain([("minor faults", stat(&d, 7)), ("major faults", stat(&d, 9)),         // major: read from disk
   ("CPU ms, user", stat(&d, 11) * 10), ("CPU ms, kernel", stat(&d, 12) * 10),  // all threads
   ("open files", ls(&format!("{d}/fd")).len() as i64)]).collect() }            // against its limit
const CALL: S = concat!(" 0 read 1 write 7 poll 9 mmap 11 munmap 17 pread ",    // the calls a thread waits in,
 "18 pwrite 19 readv 20 writev 23 select 28 madvise 35 nanosleep 42 connect ",  // by number, x86-64
 "43 accept 44 sendto 45 recvfrom 46 sendmsg 47 recvmsg 61 wait4 72 fcntl ",    // links; a child; a lock
 "73 flock 74 fsync 75 fdatasync 77 ftruncate 202 futex 230 clock_nanosleep ",  // a disk; an idle worker
 "232 epoll_wait 257 openat 270 pselect 271 ppoll 285 fallocate 288 ",          // a server's waits
 "accept4 ");                                                                   // (others by number)
pub struct Mem(File);                                                           // the memory of L, read from outside
impl Mem { pub fn new(p: u32) -> Res<Self> { er(File::open(format!(             // needs root
  "/proc/{p}/mem")), "memory of L").map(Mem) }                                  // never written to
 fn b(&self, a: u64, n: usize) -> Option<Vec<u8>> { let mut b = vec![0; n];     // n bytes at a
  self.0.read_exact_at(&mut b, a).ok()?; Some(b) }                              // none: not mapped
 fn j(&self, a: u64) -> Option<u64> { Some(r64(&self.b(a, 8)?, 0)) }            // one word
 fn text(&self, f: u64) -> Option<String> { let x = self.j(self.j(f)?)?;        // frame -> argv -> its function
  if x == 0 || x >> 58 != 0 { return None; } let h = self.b(x - 32, 32)?;       // on the heap, with its header
  let n = r64(&h, 8); if h[4..6] != [100, 0] || n == 0 || n > 64 { return None; // a lambda is type 100; its
   } let t = self.j(x + 8 * n - 8)?; if t == 0 || t >> 58 != 0 { return None; } // text is the last of its n items
  let h = self.b(t - 32, 32)?; let n = r64(&h, 8); if h[4..6] != [10, 0]        // and that text must be chars
   || n > 1 << 20 { return None; } let b = self.b(t, n.min(4096) as usize)?;    // at most 4 KB
  Some(String::from_utf8_lossy(&b).into()) }                                    // as it was typed
 pub fn stack(&self, root: u64, tid: u32) -> Option<Vec<String>> {              // the q stack of a thread, innermost
  let r = self.b(root, 16 + 1024)?; if r64(&r, 0) != 1 || r64(&r, 8) != 64      // first: the walk of
  { return None; } let y = (0..64).find(|i| r64(&r, 16 + 16 * i) == tid.into()) // recipes/frames.inc
    .map(|i| r64(&r, 24 + 16 * i))?; let h = self.b(y, 16)?;                    // this thread's stack
  let f = y + 16; let n = i64::from(r32(&h, 8) as i32) * 8                      // how deep
   + r64(&h, 0) as i64 + 8; if !(0..=48136).contains(&n) { return None; }       // inside its 6016 slots
  let (mut w, mut v) = (f + n as u64, vec![]); for _ in 0..256 {                // it moves while we read
   if w <= f + 8 || v.len() > 31 { break; } w -= 8; let mut e = self.j(w)?;     // one down
   if e & 1 == 1 { w = e - 1; if w <= f || w >= f + 48128 || w & 7 != 0         // a redirect
     { return None; } e = self.j(w)?; }                                         // the slot it names
   if e == 0 { continue; }                                                      // a barrier
   match self.text(e) { Some(t) if !t.is_empty() => v.push(t),                  // a function of the user's
    Some(_) => {} None => break } } Some(v) } }                                 // L's own; the end
pub fn threads(p: u32, root: u64, m: &mut Mask) -> Txt {                        // where each thread stands now
 let d = format!("/proc/{p}/task"); let mem = Mem::new(p);                      // for the q stacks
 let mut g: BTreeMap<String, Vec<String>> = BTreeMap::new();                    // threads that look the same are
 for t in ls(&d) { let q = format!("{d}/{t}"); let id = t.parse()               // one row (a pool has many)
   .unwrap_or(0); let sc = m.know(&one(&format!("{q}/syscall")));               // "0 0x4 ...", "running"
  let mut a = sc.split(' '); let nr = a.next().and_then(|s|                     // split it: the call's
   s.parse::<u32>().ok()); let fd = a.next().and_then(|s|                       // number, then its first
   u64::from_str_radix(s.trim_start_matches("0x"),                              // argument in hex: a handle
   16).ok()).unwrap_or(0); let c = nr.map_or(sc.clone(), |n| {                  // for calls on files and links
   let c = CALL.split_once(&format!(" {n} ")).and_then(|x| x.1.split(' ')       // c: the call by name;
    .next()).map_or(format!("call {n}"), Into::into); if matches!(n, 0 | 1 |    // for a call on a handle,
    17..=20 | 42..=47 | 72..=75 | 77 | 285 |                                    // also say what that is:
   288) {                                                                       // also say what that is:
     format!("{c}({}: {})", fd, fs::read_link(format!("/proc/{p}/fd/{fd}"))     // file or socket
      .map_or("?".into(), |l| what(&l.display().to_string(), m)))               // (sockets: section links)
    } else { c } });                                                            // any other call by name
  let mut s =                                                                   // s: the text of this
   format!("{}, state {}, in {c}, kernel {}\n  may run on CPUs {}\n",           // thread's row, without its id
   if id == p { "main thread".into() } else { m.text(&one(&format!(             // a name is a text
    "{q}/comm"))) },                                                            // (a program can set its own)
   rd(&format!("{q}/stat")).and_then(|s| Some(s.rsplit_once(") ")?.1[..1]       // R runs, S waits,
    .to_string())).unwrap_or("?".into()), m.know(&one(&format!("{q}/wchan"))),  // D waits for a disk
   rd(&format!("{q}/status")).and_then(|s| s.lines().find_map(|l| Some(l        // the CPUs it may
     .strip_prefix("Cpus_allowed_list:")?.trim().to_string())))                 // run on, as the kernel
     .unwrap_or("?".into()));                                                   // lists them
  let k = one(&format!("{q}/stack")); if k != "?" && !k.is_empty() {            // the kernel's functions
   let _ = writeln!(s, "  kernel stack: {}", m.know(&k.split(" | ").take(20)    // the twenty inner ones
    .filter_map(|l| l.split_once("] ").map(|x| x.1.split('+').next()            // by name
     .unwrap_or(""))).collect::<Vec<_>>().join(" < "))); }                      // inner < outer
  match mem.as_ref().ok().filter(|_| root > 0).and_then(|r| r.stack(root, id))  // the stack of its
   { Some(v) => for f in v.iter().rev() { let _ = writeln!(s, "  q: {}, {}",    // q functions, outermost first: the
     m.head(f, 47), f.len()); },                                                // number of a text, its bytes
   None if id == p => s += "  q: no stack could be read\n", None => {} }        // say so for the main thread
  g.entry(s).or_default().push(t); }                                            // with the others like it
 if g.is_empty() { return Err("the process is gone".into()); }                  // no thread at all
 let mut v: Vec<_> = g.into_iter().collect(); v.sort_by_key(|x| (x.1[0]         // the main thread first
  != p.to_string(), x.1.len())); Ok(v.iter().map(|(s, t)| format!(              // then the odd ones
   "{} x {s}  threads: {}\n", t.len(), t.join(" "))).collect()) }               // and their numbers
const FS: S = concat!("ext2 ext3 ext4 xfs zfs btrfs f2fs tmpfs ramfs ",         // the kinds that
 "overlay nfs nfs4 cifs smb3 ceph fuse 9p virtiofs squashfs vfat exfat ",       // are named
 "lustre gpfs");                                                                //
fn what(l: &str, m: &mut Mask) -> String { if l == "closed" || ["socket:[",     // where a handle leads: a socket, a
  "pipe:[", "anon_inode:"].iter().any(|k| l.starts_with(k)) { m.know(l) }       // pipe, by the kernel's number;
 else { m.path(l) } }                                                           // a file, by its path
fn mounts(p: u32) -> Vec<(String, String)> {                                    // mount point; type
 rd(&format!("/proc/{p}/mounts")).unwrap_or_default().lines()                   // as L sees them
  .filter_map(|l| { let mut w = l.split(' '); let (m, t, o) = (w.nth(1)?, w     // place, type, options. Never
   .next()?, w.next()?); Some((m.replace("\\040", " "), format!("{}{}", if FS   // the source: it can hold a login
    .split_whitespace().any(|f| f == t) { t } else { "of another kind" }, if o  // the one option that
    .split(',').any(|o| o == "ro") { ", read only" } else { "" }))) })          // stops a write
  .collect() }                                                                  // zfs, nfs, tmpfs
fn ino(p: impl AsRef<Path>) -> Option<(Ino, fs::Metadata)> {                    // which file is this?
 let m = fs::metadata(p).ok()?; Some(((m.dev(), m.ino()), m)) }                 // whatever its name
fn held(p: u32) -> BTreeMap<String, (Ino, String)> {                            // the files L has: path -> how
 let d = format!("/proc/{p}"); let mut v = BTreeMap::new();                     // open or mapped
 for (k, w) in [("fd", "open"), ("map_files", "mapped")] {                      // two directories of links
  for n in ls(&format!("{d}/{k}")) { let l = format!("{d}/{k}/{n}");            // each a file, a socket ..
   let Ok(t) = fs::read_link(&l) else { continue }; let t = t.display()         // its name
    .to_string(); if let Some((i, m)) = ino(&l) && m.is_file() {                // files only
     let h = if k == "fd" { format!("open as {n}, at {}, flags {}",             // where L reads or writes
      key(&format!("{d}/fdinfo/{n}"), "pos:"), key(&format!(                    // flags: octal, 1 write,
       "{d}/fdinfo/{n}"), "flags:")) } else { w.into() };                       // 2 both, 2000 append
     v.entry(t).or_insert((i, h)); } } } v }                                    // the first of its kind
fn others(p: u32, mine: &[Ino], m: &mut Mask) -> HashMap<Ino, Vec<String>> {    // who else has these files open? Two
 let mut by: HashMap<Ino, Vec<String>> = HashMap::new();                        // programs on one file is a way to lose data
 for q in ls("/proc").iter().filter_map(|q| q.parse::<u32>().ok())              // every process
  .filter(|&q| q != p && q != std::process::id()) {                             // but L, and ltrace itself
  let nm = one(&format!("/proc/{q}/comm"));                                     // by name
  for k in ["fd", "map_files"] { let d = format!("/proc/{q}/{k}");              // open or mapped
   for n in ls(&d) { if let Some((i, _)) = ino(format!("{d}/{n}"))              // the same inode, whatever
    && mine.contains(&i) { let v = by.entry(i).or_default();                    // the name
    let how = if k == "map_files" { "mapped" } else if (key(&format!(           // does it write?
     "/proc/{q}/fdinfo/{n}"), "flags:") % 10) & 3 > 0 { "WRITES" }              // flags are octal: 1 write, 2 both
     else { "reads" }; let s = format!("{} {q} ({how})", m.text(&nm));          // program, pid, how
    if !v.contains(&s) { v.push(s); } } } } } by }                              // each once
fn also(v: Option<&Vec<String>>) -> String { v.map_or(String::new(), |v|        // in capitals: this is what
  format!("\n    ALSO OPEN IN: {}", v.join(", "))) }                            // one looks for
pub fn named(p: u32, v: &[String], m: &mut Mask) -> String {                    // files by name, L need not have them open:
 let i: Vec<_> = v.iter().map(|f| ino(f).map(|x| x.0)).collect();               // reads that failed, arguments
 let by = others(p, &i.iter().flatten().copied().collect::<Vec<_>>(), m);       // one walk over /proc for all
 v.iter().zip(i).map(|(f, i)| format!("{}\n    {}{}\n", m.path(f), about(f),    // what it is, who has it
  also(i.and_then(|i| by.get(&i))))).collect() }                                // a missing one says so
pub fn args(p: u32) -> Vec<String> {                                            // the files that the command line names
 let b = fs::read(format!("/proc/{p}/cmdline")).unwrap_or_default();            // scripts, a log, a folder
 b.split(|&c| c == 0).skip(1).filter(|a| !a.is_empty() && a[0] != b'-')         // not the flags
  .map(|a| String::from_utf8_lossy(a).into()).map(|a: String| if a              // as L finds them
   .starts_with('/') { format!("/proc/{p}/root{a}") } else { format!(           // from its root
    "/proc/{p}/cwd/{a}") }).filter(|a| Path::new(a).exists()).collect() }       // or its working directory
pub fn files(p: u32, k: &mut Mask) -> Txt {                                     // each file that L has: where, how large, who else
 let h = held(p); let by = others(p, &h.values().map(|x| x.0)                   // by inode
  .collect::<Vec<_>>(), k);                                                     // in one walk
 let (mt, mut o, mut fs_) = (mounts(p), String::new(), vec![]);                 // the file systems in use
 let lib = |t: &str| t.contains(".so") || t.starts_with("/memfd")               // code is in `process`
  || t.starts_with("/dev/") || t.starts_with("/SYSV");                          // no files of the user's
  let n = h.len(); for (t, (i, how)) in h.iter().filter(|x|                     // at most 1000: an HDB
   !lib(x.0)).take(1000) {                                                      // can hold very many files
  let m = mt.iter().filter(|m| m.0 == "/" || t == &m.0 || t.starts_with(        // the longest mount
   &format!("{}/", m.0))).max_by_key(|m| m.0.len());                            // that holds it
  if let Some(m) = m && !fs_.contains(&m) { fs_.push(m); }                      // once
  let r = format!("/proc/{p}/root{t}"); let _ = writeln!(o,                     // seen from L's own root:
   "{}{}\n    {how}; {}", k.path(t), also(by.get(i)), about(&r)); }             // who else has it, what it is
 let mut s = String::new(); for m in fs_ { let df = out(Command::new("df")      // the room on each one, in KB: only
  .args(["-k", "--output=size,used,avail,pcent"]).arg(format!(                  // the figures, for a source or
   "/proc/{p}/root{}", m.0))).unwrap_or_default(); let f: Vec<_> = df.lines()   // a place can hold blanks
   .nth(1).unwrap_or("? ? ? ?").split_whitespace().map(|x| k.fig(x))            // (? without df)
   .collect(); let _ = writeln!(s,                                              // one line each
   "file system {}: {}; KB, used, free, full: {}",                              // one line each
   k.path(&m.0), m.1, f.join(" "));                                             // its place is a path
  } Ok(format!("{s}{n} files open or mapped{}\n{o}", if n > 1000 {              // all in all
  ", the first 1000 follow" } else { "" })) }                                   // no silent cut
fn when(t: i64) -> String { out(Command::new("date").args(["-u", "-d",          // a time in seconds, as text,
  &format!("@{t}"), "+%Y-%m-%d %H:%M:%S"])).map_or(t.to_string(), |s|           // by date, in UTC;
   s.trim().into()) }                                                           // the number if date fails
fn reg(p: &str) -> Res<File> { let m = er(fs::symlink_metadata(p), "")?;        // the only way to open a file by name:
 if m.is_symlink() { return Err("a link, not followed".into()); }               // ltrace is root, and a link may
 if !m.is_file() { return Err("not a regular file, not read".into()); }         // name what its owner can't read;
 let f = er(File::open(p), "")?; let k = er(f.metadata(), "")?;                 // a pipe would never answer
 if (k.dev(), k.ino()) == (m.dev(), m.ino()) { Ok(f) } else {                   // and no other file put there
  Err("changed while it was opened".into()) } }                                 // in between
pub fn about(p: &str) -> String {                                               // a file in a line: never its contents
 let m = match fs::metadata(p) { Ok(m) => m, Err(e) => return e.to_string() };  // missing, no right
 if m.is_dir() { return format!("a directory of {} names", ls(p).len()); }      // a splayed table
 let mut s = format!("{} bytes, {:o}, owner {}, changed {}", m.len(), m         // size, rights,
  .mode() & 0o7777, m.uid(), when(m.mtime()));                                  // last change
  if m.blocks() * 512 < m.len() / 2 { s +=                                      // holes
   ", sparse or compressed by the disk"; }                                      // read as zeros
 let f = match reg(p) { Ok(f) => f, Err(e) => return s + ", " +                 // no right to read, a pipe, a link
  e.trim_start_matches(": ") };                                                 // say which
 let at = |o: u64, n: usize| { let mut b = vec![0; n]; let k = f                // n bytes at o
  .read_at(&mut b, o).unwrap_or(0); b.truncate(k); b };                         // or what there is
 let h = at(0, 32); let e = at(m.len().saturating_sub(4096), 4096);             // its front and its end
 let z = |b: &[u8]| !b.is_empty() && b.iter().all(|&c| c == 0);                 // only zeros
  s += &format!(", {}", mark(&h, m.len())); if z(&h) { s +=                     // what its first bytes say;
   ", BEGINS WITH ZEROS"; }                                                     // a warning if they are all zero
 if m.len() > 4096 && z(&e) { s += ", ENDS IN 4096 ZEROS"; } s }                // blocks lost on the way
const TY: [&str; 20] = ["mixed list", "boolean", "guid", "?", "byte",           // L's types by number
 "short", "int", "long", "real", "float", "char", "symbol", "timestamp",        // as its header
 "month", "date", "datetime", "timespan", "minute", "second", "time"];          // gives them
pub fn mark(h: &[u8], n: u64) -> String {                                       // a file by its first bytes
 let t = |t: usize| TY.get(t).map_or(format!("type {t}"), |s| (*s).into());     // its name
 match h { [] => "empty".into(), [255, 1, 0, 0, ..] => "L log or list".into(),  // -l, -11!
  [255, 1, 99, ..] => "L dictionary".into(), [255, 1, 98, ..] =>                // set
   "L table".into(), [255, 1, 11, ..] => "L symbols (a sym file)".into(),       // the enumeration's domain
  [255, 1, k, ..] => format!("L value, {}", t(*k as usize)),                    // any other
  [0xfd | 0xfe, 0x20, ..] => "column of another program".into(),                // L reads these
  [0x7f, b'E', b'L', b'F', ..] => "a program".into(),                           // not data
  _ if h.len() == 32 && (1..98).contains(&h[4]) && r64(h, 8) <= n * 64          // L's own header: type at 4, count
   => format!("L column, {}, {} values", t(h[4] as usize),                      // at 8, as the file says
    r64(h, 8)), _ if h.iter().all(|c| (9..127).contains(c)) => "text".into(),   // a script, a CSV
  _ => "another kind".into() } }                                                // unknown: its bytes stay here
struct Lg<'a> { b: &'a [u8], at: usize, m: &'a mut Mask }                       // a log, and how far it reads well
impl Lg<'_> { fn n(&mut self, k: usize) -> Option<&[u8]> {                      // the next k bytes
  let r = self.b.get(self.at..self.at.checked_add(k)?)?; self.at += k; Some(r)  // none: the log ends early
   } fn z(&mut self) -> Option<String> { let r = self.b.get(self.at..)?;        // z: a name up to its zero byte;
  let k = r.iter().position(|&c| c == 0)?; self.at += k + 1;                    // none if the zero is missing,
  Some(String::from_utf8_lossy(&r[..k]).into()) }                               // as at the end of a torn file
 fn v(&mut self, dp: u32) -> Option<String> {                                   // one value: its shape, or None
  if dp > 100 { return None; } let t = self.n(1)?[0] as i8; let a = t           // nested deeper than any message
   .unsigned_abs(); let w = [0, 1, 16, 0, 1, 2, 4, 8, 4, 8, 1, 0, 8, 4,         // bytes of a value by type
  4, 8, 8, 4, 4, 4]; let sz = |k: u8| match k { 1 | 2 | 4..=19 => Some(w[k as   // w: widths; sz: the width, none
   usize]), 20..=76 => Some(4), _ => None };                                    // for type 3; enumerations take 4
  if (20..=76).contains(&a) { self.z()?; }                                      // and its domain's name
  if t == -11 { return self.z().map(|s| format!("`{}", self.m.text(&s))); }     // a symbol: a text
  if t < 0 { self.n(sz(a)?)?; return Some(name(a)); }                           // an atom: never its value
  if a >= 98 { return match a { 98 => { self.n(1)?; let d = self.v(dp + 1)?;    // a table: its columns
     Some(format!("table {d}")) } 99 | 127 => { let k = self.v(dp + 1)?;        // a dictionary: its keys,
      let v = self.v(dp + 1)?; Some(format!("({k})!{v}")) }                     // and what kind its values are
     100 => { self.z()?; self.v(dp + 1)?; Some("function".into()) }             // a lambda in a message
     101..=103 => { self.n(1)?; Some("function".into()) }                       // a verb
     106..=111 => { self.v(dp + 1)?; Some("function".into()) }                  // a verb with an adverb
  104 | 105 => { let n = r32(self.n(4)?, 0); for _ in 0..n { self.v(dp + 1)?; } // a projection
      Some("function".into()) } _ => None }; }                                  // nothing L writes
  let c = self.n(1)?[0]; if c == 0x80 { let n = r64(self.n(8)?, 0);             // a compressed vector: its size
   let n = usize::try_from(n).ok()?; let h = self.n(n)?; return Some(format!(   // then L's own image
    "{} x {}, compressed", r64(h, 8), name(a))); }                              // with its count
  let n = if c & 0x80 > 0 { r64(self.n(8)?, 0) } else { r32(self.n(4)?,         // the count: 4 bytes, or
   0).into() };                                                                 // 8 if the high bit is set
  let n = usize::try_from(n).ok().filter(|&n| n <= self.b.len())?;              // more than the file holds: damage
  if t == 11 { let mut v = vec![]; for i in 0..n { let s = self.z()?;           // symbols: column names in a
    if i < 40 { v.push(format!("`{}", self.m.text(&s))); } }                    // table, so the first 40
   return Some(v.concat()); }                                                   // as texts
  if t == 0 { let mut v = vec![]; for i in 0..n { let s = self.v(dp + 1)?;      // a list: each of them
    if i < 40 { v.push(s); } } return Some(format!("({})", v.join(";"))); }     // the first 40 shown
  self.n(n.checked_mul(sz(a)?)?)?; Some(format!("{n} x {}", name(a))) } }       // a vector: count and type
  fn name(a: u8) -> String { TY.get(a as usize).map_or("enum".into(), |s|       // the name of a type;
   (*s).into()) }                                                               // enum for those past the list
fn form(t: &str) -> String { let mut k = 0; let mut o = String::new();          // what kind of message is it?
 let mut s = false; for c in t.chars() { if c == '`' { k += 1; s = true; }      // `upd and the table count (s: in a
  else if !c.is_ascii_digit() { s &= "*#".contains(c); }                        // symbol), no other name and no
  if s && k > 2 || !s && c.is_ascii_digit() { continue; } o.push(c); } o }      // number; the types and their order do
pub fn log(p: &str, m: &mut Mask, win: usize) -> O {                            // a log: its messages, and where it breaks
 let f = reg(p).ok()?; let n = f.metadata().ok()?.len();                        // its size now
 if n < 8 && p.ends_with(".log") { return Some(format!(concat!("  {} bytes: ",  // a crash at the start,
  "too short for the head of a log\n"), n)); } let mut h = [0; 8];              // or a full disk
 f.read_exact_at(&mut h, 0).ok()?; if h[..3] != [255, 1, 0] { return None; }    // is it a log?
 let get = |o: u64| { let mut b = vec![0; (n - o).min(win as u64) as usize];    // yes: read it in pieces of
  f.read_exact_at(&mut b, o).ok()?; Some(b) };                                  // win bytes, 1 GB
 let (mut b, mut o0, mut at) = (get(8)?, 8, 0); let t0 = Instant::now();        // o0: where the piece b begins
 let (mut i, mut last, mut cut) = (0, "none".into(), false);                    // behind its head
 let mut ks: BTreeMap<String, (u64, u64, String)> = BTreeMap::new();            // form: how many, the first
 let mut o = String::new(); let bad = loop { if o0 + at as u64 == n {           // whole to
   break false; } let mut l = Lg { b: &b, at, m: &mut *m };                     // its end
  let z = b[at..].starts_with(&[0; 3]) && { let mut q = [0; 384];               // () is six zeros. As L's replay takes it,
   let q = &mut q[..(n - o0 - at as u64).min(384) as usize];                    // they are lost at 384, or to the end:
   f.read_exact_at(q, o0 + at as u64).is_ok() && q.iter().all(|&c| c == 0) };   // of the file, not of the piece b
  match (!z).then(|| l.v(0)).flatten() { Some(t) => { i += 1; at = l.at;        // one more message
    let t: String = t.chars().take(300).collect();                              // no line is endless
    if i < 4 { let _ = writeln!(o, "  message {i}: {t}"); }                     // the first three
    let k = form(&t); if ks.len() < 1000 || ks.contains_key(&k) { ks.entry(k)   // and the forms
     .or_insert((0, i, t.clone())).0 += 1; } last = t; }                        // up to a thousand
   None if at > 0 && o0 + (b.len() as u64) < n => { o0 += at as u64; at = 0;    // the piece ends in a message:
    cut = t0.elapsed().as_secs() > 60; if cut { break false; } b = get(o0)?; }  // the next begins with it; a minute
   None => break true } };                                                      // it can't be read from here
 let _ = writeln!(o, "  message {i}, the last whole one: {last}");              // what was written last
 let mut ks: Vec<_> = ks.into_values().collect(); ks.sort(); let k = ks.len();  // the rarest first: an odd one
 if k > 1 { let _ = writeln!(o, "  {k} forms, the rarest first:"); }            // stops many a replay
 for (c, i, t) in ks.iter().take(if k > 1 { 12 } else { 0 }) { let _ =          // twelve at most, each with count
  writeln!(o, "    {c} x, first message {i}: {t}"); }                           // and where it first stands
 let r = &b[at..]; let (mut z, mut k) = (0, 0); for (i, &c) in r.iter()         // a run of zeros from here on: blocks that
 .enumerate() { if c == 0 { k += 1; } else if k > 383 { break; } else { k = 0;  // the disk lost. A
   }                                                                            // message has a few itself, so
   if k > 383 { z = i + 1 - k; } } let _ = if bad { writeln!(o,                 // only a long run counts
  concat!("  BREAKS ",                                                          // 384 at least
   "at byte {}, message {}: {} bytes follow; {}"), o0 + at as u64, i + 1, n -   // where, and how much follows
    o0 - at as u64,                                                             // to the end of the file
if k > 383 {                                                                    // a long run of zeros:
  format!("{k} zeros from byte {}{}: blocks that were never written",           // say where it starts and ends
     o0 + (at + z) as u64, if z + k < r.len() { ", then data again" }           // in the middle, or at the end
     else { "" }) }                                                             // of the file
   else { "a message cut off, or damaged".into() }) }                           // a kill, a full disk
  else if cut { writeln!(o, "  only {o0} bytes were read, in a minute") }       // no silent cut
  else { writeln!(o, "  whole: {i} messages, {n} bytes") }; Some(o) }           // nothing wrong with it
pub fn logs(v: &[String], m: &mut Mask) -> Txt {                                // the logs among these files
 let mut o = String::new(); for p in v { if let Some(t) = log(p, m, 1 << 30) {  // by their head
  let _ = write!(o, "{}\n{t}", m.path(p)); } }                                  // each with its story
 if o.is_empty() { Err("no log among the files".into()) } else { Ok(o) } }      // or none
pub fn open_logs(p: u32) -> Vec<String> { held(p).keys().filter(|k| k           // the logs that L has open
 .contains(".log")).map(|k| format!("/proc/{p}/root{k}")).collect() }           // in L's own root
pub fn socks(p: u32, m: &mut Mask) -> Txt {                                     // the links that L has now, in L's own
 links(&out(Command::new("nsenter").args(["-n", "-t", &p.to_string(), "ss",     // network (a container)
  "-xtanp"])).ok_or("nsenter and ss give nothing here")?, p, m) }               // both ends of Unix links
pub fn links(u: &str, p: u32, m: &mut Mask) -> Txt {                            // what ss says: kind, state, unread, unsent,
 let v: Vec<(Vec<&str>, &str)> = u.lines().map(|l| { let (h, u) = l             // here, there, users. A Unix end is two
  .split_once(" users:(").unwrap_or((l, "")); (h.split_whitespace().collect(),  // words: a path and its inode
 u) }).collect(); let mut o = String::from(concat!("KIND STATE UNREAD UNSENT ", // the head of the table
   "HERE THERE HANDLE (CLOSE-WAIT: the peer closed, L did not)\n"));            // with a hint
 let me = format!("pid={p},"); for (w, u) in v.iter().filter(|(w, u)|           // those of L
   u.contains(&me) && w.len() > 5) { let ux = w[0].starts_with("u_");           // an address or a path is a text,
  let ok = w.len() == if ux { 8 } else { 6 }; let e: Vec<_> = if ok { w[4..]    // an inode a figure; a blank in
   .iter().enumerate().map(|(i, a)| if ux && i % 2 == 1 || *a == "*" {          // a path makes more words of it:
    m.fig(a) } else { m.text(a) }).collect() } else { vec![m.text(&w[4..]       // then both ends are one text
    .join(" "))] }; let _ = writeln!(o, "{} {} {} {} {} fd {}", w[0], w[1],     // kind and state: words of the list
   m.fig(w[2]), m.fig(w[3]), e.join(" "), m.fig(u.split(&me).nth(1)             // last, L's own handle
    .and_then(|x| x.strip_prefix("fd=")?.split([')', ',']).next())              // behind its pid
    .unwrap_or("?")));                                                          // in the list of users
  let Some((r, u)) = v.iter().find(|(r, _)| ux && ok && r.len() == 8 &&         // a Unix link: its other end is
   r[5] == w[7]) else { continue };                                             // the one with that inode
  let pd = u.split("pid=").nth(1).and_then(|x| x.split(',').next()?             // its process: a number, or no
   .parse::<u32>().ok()).map_or("?".into(), |n| n.to_string());                 // file of /proc is opened;
  let c = rd(&format!("/proc/{pd}/cmdline")).unwrap_or_default()                // and by its command line
   .replace('\0', " ");                                                         // (a program that runs from memory has no name)
  let _ = writeln!(o, concat!("  other end: {}, pid {pd}, state {}, ",          // whose turn is it? A request
   "{} bytes unread there: {}"), m.text(r[4]), m.know(&one(&format!(            // that nobody reads hangs the asker
    "/proc/{pd}/wchan"))), m.fig(r[2]), m.text(c.trim()), pd = pd); } Ok(o) }   // that is all
pub fn kernel(p: u32, m: &mut Mask) -> Txt {                                    // what the kernel said: a kill, a crash, a bad disk
 let i = out(Command::new("dmesg").args(["--time-format", "iso"]));             // each line with its time of day,
 let iso = i.is_some(); let s = i.or_else(|| out(&mut Command::new("dmesg")))   // or without
  .ok_or("dmesg gives nothing here")?; let me = p.to_string();                  // (no right to it)
 let v: Vec<String> = s.lines().filter_map(|l| { let k = l.to_lowercase();      // the lines with the pid of L,
  let mut w: Vec<S> = ["killed process", "segfault", "general protection",      // or about memory, crashes,
   "i/o error", "zfs", "ext4-fs error", "xfs (", "nfs:", "hung task",           // file systems
   "blocked for more", "bad page", "mce:", "hardware error", "soft lockup"]     // and disks:
   .into_iter().filter(|w| k.contains(w)).collect(); if p > 0 && l.split(|c:    // which of these words,
    char| !c.is_ascii_digit()).any(|w| w == me) { w.push("names this L"); }     // whether L is meant;
  (!w.is_empty()).then(|| format!("{} {}: {}", if iso { l.get(..19)             // the line is a text: a kernel
   .unwrap_or("").replace('T', " ") } else { String::new() }, w.join(", "), m   // can log what a command
   .text(l))) }).collect(); let n = v.len().saturating_sub(40);                 // was started with. The last 40
 if v.is_empty() { return Ok("nothing about L, memory, crashes or disks\n"      // good news is news
  .into()); } Ok(format!("{n} older lines left out\n{}\n", v[n..]               // no silent cut
  .join("\n"))) }                                                               // all of them
fn quoted(s: &str) -> (String, usize) {                                         // an L string: its text, its end
  let b = s.as_bytes(); let (mut o, mut i) = (vec![], 1); while i < b.len() &&  // from behind the first
   b[i] != b'"' {                                                               // quote to the closing one
  if b[i] == b'\\' && i + 1 < b.len() { if let Some(c) = s.get(i + 1..i +       // an escape: three octal
   4).and_then(|x| u8                                                           // digits, as in \012,
  ::from_str_radix(x, 8).ok()) { o.push(c); i += 4; } else { o.push(b[i + 1]);  // or else the one char
   i += 2; } }                                                                  // after it, as in \"
  else { o.push(b[i]); i += 1; } } (String::from_utf8_lossy(&o).into(), i + 1)  // any other byte as it is;
   }                                                                            // the end: just past the quote
pub fn crash(dir: &str, m: &mut Mask) -> Txt {                                  // L's own crash files, PID.crash.l
  let mut v: Vec<_> = ls(dir).into_iter().filter(|n| n.ends_with(".crash.l") || // the crash files and
   n .starts_with("core")).filter_map(|n| { let p = format!("{dir}/{n}");       // the core files, each with
   Some((fs::metadata(&p).ok()?                                                 // its time of change
   .mtime(), n, p)) }).collect(); v.sort(); v.reverse(); if v.is_empty() {      // the newest first
  return Ok("no crash file in L's working directory\n".into()); }               // L didn't crash there
  let mut o = String::new(); for (t, n, p) in v.iter().take(5) { let _ =        // the five newest, each
   writeln!(o, "{}, {}", m.text(n), when(*t));                                  // with its number and time
  if n.starts_with("core") { continue; } let mut b = vec![]; if let Err(e) =    // a core is only named; of a crash
   reg(p).and_then(|f| er(f.take(1 << 18).read_to_end(&mut b), "read")) {       // file 256 KB: more isn't L's
   let _ = writeln!(o, "  not read: {e}"); }                                    // or why not
  let s = String::from_utf8_lossy(&b);                                          // the text
  for l in s.lines().take(2000) { let r = l.split_once(';').map_or("", |x| x    // its first 2000 lines, by what
   .1); let (a, e) = quoted(r); let z = r.get(e..).unwrap_or(""); let fig = |s: // stands first. fig: only numbers
   &str| s.chars().all(|c| c.is_ascii_digit() || ";)-".contains(c)); let _ =    // follow
   if l.starts_with("(`f;") { let f = quoted(z.get(1..).unwrap_or("")).0;       // a function: its namespace,
    writeln!(o, "  function {} in {}, {}", m.head(&f, 47), m.text(&a), f.len()) // its text, and how long
   } else if l.starts_with("(`bid;") && a.bytes().all(|c| c                     // the build id: the only place
    .is_ascii_hexdigit()) { writeln!(o, "  build id {}", m.know(&a)) }          // that has it when L is gone
   else if l.starts_with("(`a;") && fig(z) { writeln!(o, "    {}{z}", m         // a parameter: its name; type,
    .text(&a)) } else if ["(`crash;", "(`end;"].iter().any(|k| l                // attribute, count;
    .starts_with(k)) && fig(r) { writeln!(o, "  {l}") } else {                  // signal and thread; the end.
    writeln!(o, "  {}", m.text(l)) }; } }                                       // L writes no other line
  if v.len() > 5 { let _ = writeln!(o, "({} older ones left out)", v.len() -    // say how many older files
   5); } Ok(o) }                                                                // were left out
fn tail(f: &File, m: &mut Mask) -> Txt {                                        // the last 200 lines of a text file
 let n = er(f.metadata(), "size")?.len(); let at = n.saturating_sub(65536);     // 64 KB at most
 let mut b = vec![0; (n - at) as usize]; let k = er(f.read_at(&mut b, at),      // from its end
  "read")?; b.truncate(k); let s = String::from_utf8_lossy(&b);                 // any bytes
 let v: Vec<&str> = s.lines().skip(usize::from(at > 0)).collect();              // whole lines
 let c = v.len().saturating_sub(200); let mut o = String::new();                // the last ones
 if c + at as usize > 0 { o += "(older lines left out)\n"; }                    // said
 for g in v[c..].chunk_by(|a, b| a == b) { let _ = writeln!(o, "{}{}", if       // the same line once: an error
  g[0].starts_with('\'') { format!("'{}", m.error(&g[0][1..])) } else { m       // of L's by its word, any other
  .text(g[0]) }, if g.len() > 1 { format!("  ({} times)", g.len()) } else {     // and how often
   String::new() }); } if o.is_empty() { o += "(nothing)\n"; } Ok(o) }          // an empty file is said
type Out = Vec<(String, Res<File>)>;                                            // 1 and 2: where they go
pub fn outs(p: u32) -> Out { let mut v: Out = vec![]; for i in [1, 2] {         // opened at the start: a dying L
 let l = format!("/proc/{p}/fd/{i}"); let n = fs::read_link(&l).map_or(         // takes its handles with it
  "closed".into(), |x| x.display().to_string());                                // a file, a pipe, a terminal
 if v.iter().all(|x| x.0 != n) { let f = er(fs::metadata(&l), "gone")           // often one file for both
  .and_then(|m| if m.is_file() { er(File::open(&l), "no right") } else {        // only a file can be read
   Err("not a file: ltrace can't read it back".into()) }); v.push((n, f)); }    // (journald, a console)
 } v }                                                                          // one or two
pub fn output(v: Out, m: &mut Mask) -> Txt { Ok(v.into_iter().map(|(n, f)|      // what L printed, at the end
 format!("{}\n{}", what(&n, m), f.and_then(|f| tail(&f, m))                     // of the run
  .unwrap_or_else(|e| e + "\n"))                                                // of the run
 ).collect()) }                                                                 // or why not
pub fn place(p: u32, cwd: &std::io::Result<String>, f: &str) -> String {        // a path of L, seen from here
 let r = format!("/proc/{p}/root"); let r = if Path::new(&r).join("proc")       // in L's own root while it
  .exists() { r } else { String::new() }; if f.starts_with('/') {               // lives (a container)
  format!("{r}{f}") } else { format!("{r}{}/{f}", cwd.as_ref().map_or("",       // a full path as it is, else
   |c| c.trim_end_matches('/'))) } }                                            // from its working directory
pub fn folder(d: &str, m: &mut Mask) -> Txt {                                   // an HDB from outside: names, never contents
  let (mut v, mut o, mut n) = (vec![PathBuf::from(d)], String::new(), 0); while // a stack of folders still
   let Some(p) = v.pop() {                                                      // to walk, depth first
  let s = p.display().to_string(); let l = match fs::read_dir(&p) { Ok(_) =>    // a folder that can't be
   ls(&s), Err(e) => {                                                          // read says why, and
  let _ = writeln!(o, "{}: {e}", m.path(&s)); continue; } };                    // the walk goes on; then
  let mut k = vec![]; for f in                                                  // each name in it
   l { let q = p.join(&f);                                                      // each name in it
  let t = q.display().to_string(); if fs::symlink_metadata(&q).is_ok_and(|m|    // a link is not
   m.is_symlink()) {                                                            // followed (no loops),
  let _ = writeln!(o, "{} -> {}", m.path(&t), fs::read_link(&q).map_or(         // only where it points
   "?".into(), |l| m.path(&l.display().to_string()))); }                        // is written
  else if q.is_dir() { k.push(q); } else { n += 1; if n <= 5000 { let _ =       // a folder waits its turn;
   writeln!(o, "{}: {}", m.path(&t), about(&t)); } } }                          // of files, the first 5000 are shown
  k.reverse(); v.extend(k); }                                                   // the folders in order
  if n > 5000 { let _ = writeln!(o, "({} more files not shown)", n - 5000); }   // say how many more
   Ok(o) }                                                                      // files there are
  pub fn folder_logs(d: &str) -> Vec<String> { ls(d).into_iter().map(|n|        // the files right in the
   format!("{d}/{n}")) .filter(|p| Path::new(p).is_file()).collect() }          // folder; log() picks the logs
