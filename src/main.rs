//! ltrace: watch a running L through its built-in USDT probes (Linux x86-64).
//! Usage: sudo ./ltrace [PID] RECIPE [SEC] | list | setup | help | svg | fold
use std::collections::{BTreeSet, HashMap}; use std::ffi::{CStr, OsStr};         // probes, dev/ino; NUL-ended names, argv
use std::env::consts::{ARCH, OS}; use std::process::{Command, ExitCode};        // target; subcmds, exit status
use std::fs::{self, File, Permissions}; use std::path::{Path, PathBuf};         // /proc, ELF; exe, tracer paths
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};                  // pread, dev/ino/uid/mode
use std::os::unix::process::CommandExt; mod flame;                              // exec into bpftrace; flame graphs
type Res<T = ()> = Result<T, String>; type S = &'static str;                    // error string; static table text
type Rec = (S, S, S, S); type Chk = (S, S, fn() -> Res<String>);                // name/path/desc/.bt; name/fix/check
const PIN: S = include_str!("../BPFTRACE"); type V3 = (u32, u32, u32);          // single pin: ver, url, sha; a.b.c
const CACHE: S = "/var/cache/ltrace"; const AP: S = "squashfs-root/AppRun";     // root-owned cache; extracted runner
fn mn() -> V3 { parse_ver(pin("version")).expect("pin") }                       // floor = the pinned tracer version
fn ap() -> PathBuf { Path::new(CACHE).join(pin("sha256")).join(AP) }            // the pinned tracer's runner
const FM: S = "eval function load read decode task lock heap error mark bang";  // 11 public LPT families
macro_rules! recipes { ($(($n:expr,$s:expr,$d:expr),)*) => { &[$(($n,           // closed registry: name,
 concat!("recipes/", $s, ".bt"), $d, include_str!(concat!("../recipes/",        // recipes/STEM.bt, desc,
 $s, ".bt"))),)*] }; } const REC: &[Rec] = recipes![                            // embedded body; in menu order
("top","top","live 2s overview: evals, fns, heap, errors, pool, doors"),        // live 2s dashboard
("evals","eval_latency","which queries are slow (>50ms), latency by kind"),     // slow > 50 ms + histogram
("clients","workload","who is loading L: evals/s, busy ms, share by source"),   // stem workload still works
("calls","function_time","which q fns eat time: self/incl us, latency"),        // q lambda self/incl, per call
("bangs","bangs","which -N! doors are hot or slow, by door and q fn"),          // bang__start/done
("errors","errors","hidden or storming errors (trapped too), by q stack"),      // raised + swallowed errors
("heap","heap","is memory growing: KB/s, by q stack and eval"),                 // heap__grow carries qstack
("files","files","where \\l loads (self/incl) and file reads spend time"),      // \l loads and file reads
("decodes","decodes","compressed column decodes by codec; flags whole cols"),   // whole columns alerted
("pool","pool","is the -s N pool busy or skewed: busy %, skew, tasks"),         // worker pool busy and skew
("locks","locks","internal lock contention: waits, us, lock + q stack"),        // zero cost when uncontended
("ipc","ipc","socket bytes, retries, EOFs and errors by handle"),               // USE of the network
("faults","faults","page faults by q function: cold columns, new memory"),      // USE of memory; a sampler
("tsa","tsa","thread states: run, queue, lock, I/O, idle; slow evals split"),   // run_delay splits queue/block
("cpu","cpu","on-CPU flame graph by q function; main and pool CPU %"),          // a sampler: no -p, no USDT
("off","off","off-CPU flame graph: why work blocks, by q and kernel"),];        // blocked ns at switch-in
const GRP: [(S, S); 3] = [("top", "workload"), ("tsa", "TSA: thread states"),   // help's method headings, each
 ("errors", "USE: use, saturation and errors, per resource")];                  // above the recipe it names
const SCHED: S = include_str!("../recipes/sched.inc");                          // L_SCHED: tsa, off share it
const WALK: S = include_str!("../recipes/frames.inc");                          // L_WALK: the q-frame walk
const NEED: S = "this ltrace needs an L build with the new probe format";       // abi() refusal, setup WARN
#[derive(Debug, PartialEq, Eq)] enum Cmd { Help(Option<String>), Ver,           // parsed CLI subcommand
 Setup(bool, Option<String>), List(Option<u32>, bool),                          // check-only + FILE; probes
 Run(Option<u32>, String, Option<u32>), Flame(bool, Option<String>) }           // PID, recipe or FILE.bt, SEC; svg?
fn er<T, E: std::fmt::Display>(r: Result<T, E>, w: &str) -> Res<T> {            // add context to io errors
 r.map_err(|e| format!("{w}: {e}")) }                                           // uniform "who: err" text
fn rd(p: &str) -> Option<String> { fs::read_to_string(p).ok() }                 // optional /proc or /boot read
fn out(c: &mut Command) -> Option<String> { c.output().ok().filter(|o|          // child stdout iff rc 0
 o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into()) }       // stdin closed, output captured
fn chm(p: &Path, m: u32) -> Res {                                               // set exact unix file mode
 er(fs::set_permissions(p, Permissions::from_mode(m)), "chmod") }               // override process umask
fn is_pub(nm: &str) -> bool {                                                   // true iff public LPT probe
 FM.split(' ').any(|f| f == nm.split_once("__").map_or(nm, |x| x.0)) }          // family prefix before "__"
fn abi(ps: &BTreeSet<String>) -> Res { ps.contains("bang__start").then_some(()) // probe format gate: the new
 .ok_or_else(|| NEED.into()) }                                                  // format has l:bang__start
fn is_root() -> bool { fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) } // euid 0: /proc/self's owner
fn pin(k: &str) -> &'static str { PIN.lines().find_map(|l| { let mut w =        // parse key from BPFTRACE pin
 l.split_whitespace(); (w.next() == Some(k)).then(|| w.next())? }).expect(k) }  // skip # comments; tok 1 -> 2
fn rec(nm: &str) -> Option<&'static Rec> { REC.iter().find(|r| r.0 == nm        // by name, or file stem
 || r.1 == format!("recipes/{nm}.bt")) }                                        // workload = clients
fn help_all(w: &mut impl std::io::Write) { let _ = write!(w, concat!(           // <= 80-col usage + recipes:
  "ltrace: watch a running L live, via its built-in probes (Linux x86-64)",     // what it is, where; the run,
  ".\n  sudo ./ltrace [PID] RECIPE [SEC]   run a recipe below, or FILE.bt\n ",  // list and setup forms (with
  " sudo ./ltrace [PID] list [all]     the probes this L carries\n  sudo ",     // the pinned version), the
  "./ltrace setup [FILE|--check] check host, install bpftrace {}\n  ./ltrace",  // flame graph forms and help
  " svg|fold [FILE]           a run's flame graph, or folded stacks\n  ./",     // (no root), the version
  "ltrace help [RECIPE] | -V        usage, how to read a recipe; version\n",    // form
  "PID: auto-picked if one L runs; else pass it (.z.i in L, or ps -ef).\nSEC",  // how to find the PID; SEC
  ": stop and print (it counts the ~1 s attach); else Ctrl-C does.\nIn FILE",   // from launch; own scripts:
  ".bt write L_BIN for the program path, L_PID for its pid. Type ./ltrace:\n",  // L_BIN, L_PID; sudo may
  "sudo may find a distro ltrace first.\nrecipes, by method:\n"),               // find a distro ltrace first;
  pin("version"));                                                              // {} is the pin; then the
 for r in REC { if let Some(g) = GRP.iter().find(|g| g.0 == r.0) { let _ =      // REC rows; a GRP heading
  writeln!(w, " {}", g.1); } let _ = writeln!(w, "  {:<10}{}", r.0, r.2); }     // opens each group; rows
 let _ = write!(w, concat!("flame graph: sudo ./ltrace cpu 10 | ./ltrace svg",  // generated, never copied; a
  " > cpu.svg\nfirst minute: errors 10, clients 10, then tsa 5\n")); }          // flame graph; first minute
fn help_rec(nm: &str, w: &mut impl std::io::Write) -> Res {                     // how to read one recipe
 let r = rec(nm).ok_or_else(|| format!("unknown recipe '{nm}'; valid: {}",      // unknown: list the names
  REC.iter().map(|r| r.0).collect::<Vec<_>>().join(", ")))?;                    // in menu order
 let _ = writeln!(w, "{} ({})", r.0, r.1); for l in r.3.lines().take(3) {       // name, file; its header's
  let _ = writeln!(w, "{}:{}", l[3..7].to_lowercase(), &l[8..]); }              // ASKS, READ, COST lines (the
 let _ = writeln!(w, "run:  sudo ./ltrace {} 10  (or Ctrl-C)", r.0); Ok(()) }   // unit tests gate them); a run
fn parse_ver(tx: &str) -> Option<V3> { tx.split_whitespace().find_map(|tk| {    // first v?D+.D+(.D+)? token
 let mut it = tk.strip_prefix('v').unwrap_or(tk).split(|c: char|                // strip optional leading v,
  !c.is_ascii_digit() && c != '.').next()?.split('.'); let v =                  // drop -dirty/-1ubuntu1 tail
  (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()                // require major and minor,
  .map_or(Some(0), |p| p.parse().ok())?); it.next().is_none().then_some(v) }) } // patch 0; no 4th part
fn chk_cfg(tx: &str) -> Res<String> { let ks = ["CONFIG_UPROBE_EVENTS=y",       // uprobes + bpf() syscall
 "CONFIG_BPF_SYSCALL=y"]; let ms: Vec<_> = ks.into_iter().filter(|&k|           // exact line: "# .. not set",
 !tx.lines().any(|l| l.trim() == k)).collect(); if ms.is_empty() {              // =n and prefixes all fail
  Ok(ks.join(", ")) } else { Err(format!("missing {}", ms.join(", "))) } }      // pass, or name what is missing
fn tc(bt: &Path, sec: Option<u32>) -> Command { let mut a = vec![];             // tracer argv, gate and run:
 let s = sec.map(|s| s.to_string()); if let Some(s) = s.as_deref() { a.extend(  // SIGINT after SEC prints
  ["timeout", "--preserve-status", "-s", "INT", s].map(OsStr::new)); }          // like Ctrl-C does; cached
 if is_root() { a.extend(["unshare", "--mount", "--propagation", "private"]     // AppRun always runs in a private
  .map(OsStr::new)); } a.push(bt.as_os_str()); let mut c = Command::new(        // mount ns (never leaks a mount);
  a.remove(0)); c.args(a).env("APPIMAGE_EXTRACT_AND_RUN", "1"); c }             // first word is the program
fn gate(bt: &Path) -> Res<V3> { let v = out(tc(bt, None)                        // check --version >= the pin:
 .arg("--version")).and_then(|s| parse_ver(&s)).ok_or_else(|| format!(          // rc 0 + version, else one
 "cannot read the bpftrace version of {}", bt.display()))?; if v < mn() {       // shared gate error text
  return Err(format!(concat!("bpftrace {}.{}.{} is too old (need {}): ",        // refuse < pin pre-attach
  "run  sudo ./ltrace setup"), v.0, v.1, v.2, pin("version"))); } Ok(v) }       // setup hint; else version
fn a4(x: usize) -> Option<usize> { x.checked_add(3).map(|v| v & !3) }           // 4-byte ELF note alignment
fn le<const N: usize>(b: &[u8], i: usize) -> [u8; N] {                          // panic-free LE slice copy
 b.get(i..i + N).and_then(|s| s.try_into().ok()).unwrap_or([0; N]) }            // zero if slice too short
fn r32(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(le(b, i)) }              // decode LE u32 at offset i
fn r64(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(le(b, i)) }              // decode LE u64 at offset i
fn walk_notes(b: &[u8], out: &mut BTreeSet<String>) { let mut o = 0usize;       // parse ELF SHT_NOTE section
 while let Some((ty, nm, dc, de)) = o.checked_add(12).and_then(|ns| {           // 12-byte Elf64_Nhdr, then
  let h = b.get(o..ns)?; let ne = ns.checked_add(r32(h, 0).try_into().ok()?)?;  // checked owner end,
  let ds = a4(ne)?; let de = ds.checked_add(r32(h, 4).try_into().ok()?)?;       // 4-aligned desc + desc end;
  Some((r32(h, 8), b.get(ns..ne)?, b.get(ds..de)?, de)) }) {                    // truncated note stops walk
  if ty == 3 && nm == b"stapsdt\0" && let Some(sv) = dc.get(24..)               // NT_STAPSDT + skip 3 u64s,
   .and_then(|r| CStr::from_bytes_until_nul(r.strip_prefix(b"l\0")?).ok()?      // provider "l\0", then a
   .to_str().ok()).filter(|s| !s.is_empty()) { out.insert(sv.into()); }         // non-empty NUL-ended UTF-8
  let Some(nx) = a4(de).filter(|&v| v > o) else { break }; o = nx; } }          // next 4-aligned note offset
fn secs(f: &File) -> Option<([u8; 64], Vec<u8>)> { let mut eh = [0u8; 64];      // Ehdr + section header table:
 f.read_exact_at(&mut eh, 0).ok()?; let (so, s) = (r64(&eh, 40), r32(&eh, 58)); // e_shoff; e_shentsize, e_shnum
 (eh.starts_with(b"\x7fELF\x02\x01") && so > 0 && s as u16 == 64 && (1..=4096)  // an ELF64 LE with 64-byte
  .contains(&(s >> 16))).then_some(())?; let mut sh = vec![0; (s >> 16) as      // headers, at most 4096 of
 usize * 64]; f.read_exact_at(&mut sh, so).ok()?; Some((eh, sh)) }              // them; else None: not read
fn sec(f: &File, s: &[u8]) -> Vec<u8> { let mut b = vec![0; usize::try_from(    // pread one section's bytes,
 r64(s, 32)).ok().filter(|&n| n <= 16 << 20).unwrap_or(0)];                     // at most 16 MiB; empty on
 if f.read_exact_at(&mut b, r64(s, 24)).is_err() { b.clear(); } b }             // a bad size or read
fn elf_probes(f: &File) -> BTreeSet<String> { let mut out = BTreeSet::new();    // the l:* stapsdt notes of
 for s in secs(f).map(|x| x.1).unwrap_or_default().chunks_exact(64) { if r32(   // each SHT_NOTE (7)
  s, 4) == 7 { walk_notes(&sec(f, s), &mut out); } } out }                      // section
fn fr(p: u32) -> Option<u64> { let x = format!("/proc/{p}/exe");                // l_frames' address in L p
 let f = File::open(&x).ok()?; let (eh, sh) = secs(&f)?;                        // for the walk: no uaddr(),
 let hs = sh.chunks_exact(64); let ds = hs.clone().find(|s| r32(s, 4) == 11)?;  // a sampler has no USDT;
 let (sy, st) = (sec(&f, ds), sec(&f, hs.clone().nth(r32(ds, 40) as usize)?));  // .dynsym (11), its strings
 let v = r64(sy.chunks_exact(24).find(|e| st.get(r32(e, 0) as usize..)          // (sh_link): the symbol
  .is_some_and(|n| n.starts_with(b"l_frames\0")))?, 8);                         // named l_frames, its value
 if le::<2>(&eh, 16) == [2, 0] { return Some(v); } let i = fs::metadata(&x)     // ET_EXEC: as linked; else
  .ok()?.ino(); rd(&format!("/proc/{p}/maps"))?.lines().find_map(|l| {          // PIE: + the load base, the
  let w: Vec<_> = l.split_whitespace().collect(); (w.get(2)?                    // map of this exe (by inode,
   .trim_start_matches('0').is_empty() && w.get(4)?.parse() == Ok(i)).then(||   // a memfd's too) at file
   u64::from_str_radix(w[0].split('-').next()?, 16).ok().map(|b| b + v))? }) }  // offset 0
fn pid_probes(p: u32) -> Res<BTreeSet<String>> { let d = format!("/proc/{p}");  // validate explicit PID is L
 if !Path::new(&d).exists() { return Err(format!("no process {p}")); }          // PID not running
 let x = format!("{d}/exe"); let ps = elf_probes(&er(File::open(&x),            // magic link reaches memfd
  &format!("cannot read {x}"))?); ps.contains("eval__start").then_some(ps)      // L always carries eval__start
  .ok_or_else(|| format!("process {p} has no L probes")) }                      // non-L binary error
fn pick_l(pd: Option<u32>) -> Res<(u32, BTreeSet<String>)> {                    // explicit PID or auto-find
 if let Some(p) = pd { return Ok((p, pid_probes(p)?)); }                        // user supplied explicit PID
 let (me, mut sn) = (std::process::id(), HashMap::new()); let ht: Vec<u32> =    // skip self; each (dev, ino)
  er(fs::read_dir("/proc"), "cannot read /proc")?.flatten().filter_map(|e|      // scanned once: numeric
  e.file_name().to_str()?.parse().ok()).filter(|&p| p != me && fs::metadata(    // /proc entries whose exe
  format!("/proc/{p}/exe")).is_ok_and(|m| *sn.entry((m.dev(), m.ino()))         // (a memfd's too) carries
  .or_insert_with(|| File::open(format!("/proc/{p}/exe")).is_ok_and(|f|         // l:eval__start; kthreads
  elf_probes(&f).contains("eval__start"))))).collect(); match &ht[..] {         // and zombies have no exe
  [p] => Ok((*p, pid_probes(*p)?)), [] => Err(concat!("no running L found: ",   // unique L: load its probes;
   "start one, or give its PID (.z.i)").into()), many => Err(many.iter().map(   // none; several: list each
   |p| format!("\n  {p}  {}", String::from_utf8_lossy(&fs::read(format!(        // PID with its cmdline, NULs
   "/proc/{p}/cmdline")).unwrap_or_default()).replace('\0', " ").trim()))       // as spaces; attach to none
   .fold("several L processes; give a PID:".into(), |a: String, l| a + &l)) } } // (/proc lists PIDs in order)
fn on_path(bin: &str) -> Option<PathBuf> {                                      // locate executable on PATH
 std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(bin)).find(   // search each PATH entry
  |p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)) }    // executable regular file
fn chk_c(opt: bool) -> Res<u32> { let (c, mut md) = (Path::new(CACHE), 0);      // cache owner/mode, -> mode:
 for (i, p) in [c.into(), c.join(pin("sha256")), ap()].iter().enumerate() {     // dir, sha dir, runner
  let m = match if i < 2 { fs::symlink_metadata(p) } else { fs::metadata(p) } { // no symlinked dirs
   Ok(m) => m, Err(e) if opt && e.kind() == std::io::ErrorKind::NotFound        // setup check: absent is ok
    => { if i == 0 { return Ok(0); } continue; }                                // no cache yet, or partial
   Err(e) => return Err(format!("unsafe cache {}: {e}", p.display())) };        // stat error fails closed
  md = if i == 0 { m.mode() } else { md }; if (i < 2 && !m.is_dir())            // keep dir mode; dirs are
   || m.uid() != 0 || m.mode() & 0o022 != 0 { return Err(format!(               // dirs, all root-owned,
   "unsafe cache {}: must be root-owned, no g/o+w", p.display())); } } Ok(md) } // not g/o+w; mode or 0
fn find_bt() -> Res<(PathBuf, V3)> { let p = match std::env::var_os(            // (tracer, version) from
 "LTRACE_BPFTRACE") { Some(v) if v.is_empty() =>                                // 1. the env override, no
  Err("LTRACE_BPFTRACE is empty")?, Some(v) => v.into(), None if ap().exists()  // fallback (empty fails
  => { chk_c(false)?; ap() } None => on_path("bpftrace").ok_or(                 // closed); 2. the safe pinned
  "no bpftrace: run  sudo ./ltrace setup")? }; gate(&p).map(|g| (p, g)) }       // cache; 3. PATH; all gated
const CHECKS: &[Chk] = &[("os+arch", "use Linux x86-64", || { let s =           // setup checks, all run: 1. the
  format!("{OS} {ARCH}"); if s == "linux x86_64" { Ok(s) } else { Err(s) } }),  // target, fixed at compile time
 ("config", "use a kernel with CONFIG_UPROBE_EVENTS, CONFIG_BPF_SYSCALL",       // 2. kernel options:
  || rd("/proc/sys/kernel/osrelease").and_then(|r| rd(&format!(                 // /boot/config-RELEASE,
  "/boot/config-{}", r.trim()))).or_else(|| out(Command::new("gzip").args([     // else /proc/config.gz
  "-dc", "/proc/config.gz"])).filter(|s| !s.is_empty())).map_or_else(|| Ok(     // unpacked, non-empty;
  "WARN cannot verify (no kernel config found)".into()), |t| chk_cfg(&t))),     // unreadable: warn only
 ("root", "sudo ./ltrace setup", || is_root().then(|| "euid 0".into())          // 3. needed to attach
  .ok_or_else(|| "not root".into())),                                           // and to read /proc/PID/exe
 ("bpftrace", "sudo ./ltrace setup", || if !is_root() && ap().exists()          // 4. pinned or PATH tracer; a
  && chk_c(true).is_ok() { Ok("WARN pinned cache (checked as root)".into()) }   // user cannot run AppRun: WARN
  else { find_bt().map(|(p, v)| format!("v{}.{}.{} ({})", v.0, v.1, v.2, if     // version and "pinned" or the
  p.starts_with(CACHE) { "pinned".into() } else { p.display().to_string() }))   // tracer's path; an error
  .map_err(|e| e.split(": run").next().unwrap_or_default().into()) }),          // without the fix hint
 ("bpf", "root, CAP_BPF+CAP_PERFMON+CAP_SYS_ADMIN (unshare), no lockdown", || { // 5. the tracer loads a program:
  if !is_root() { return Ok("WARN skipped (needs root)".into()); }              // loading needs root
  let mut c = tc(&find_bt().map_err(|_| "no usable bpftrace")?.0, Some(3));     // run 3 s, then SIGINT (no
  out(c.args(["-e", concat!("BEGIN { @a[1] = sum(2); for ($i : 0..2) { @t ",    // exit()): sum(), a range
  "= sum($i); } printf(\"ok %ld\\n\", (int64)@a[1] + (int64)@t); clear(@a);",   // loop, a per-CPU read in
  " clear(@t); }")])).filter(|s| s.contains("ok 3")).map(|_| "loads and runs"   // kernel; attach is first
  .into()).ok_or_else(|| "bpftrace cannot load a program".into()) }),           // proven by a recipe
 ("tools", "install coreutils, util-linux and curl (or wget)", || { let ms =    // 6. helpers setup and run use:
  ["unshare", "timeout", "sha256sum", "curl"].into_iter().filter(|&t| on_path(  // util-linux, coreutils and
  t).is_none() && (t != "curl" || on_path("wget").is_none())).collect::<Vec<_>  // either downloader; all
  >(); ms.is_empty().then(|| "all found".into()).ok_or(ms.join(", ")) }),       // found, or those missing
 ("cache", concat!("sudo chown -R root:root /var/cache/ltrace && sudo ",        // 7. root-owned cache:
  "chmod -R go-w /var/cache/ltrace"), || chk_c(true).map(|m| match m {          // the exact repair command;
  0 => "no cache yet".into(), m => format!("{CACHE} mode {:o}", m & 0o777) })), // absent is fine
 ("L", "", || pick_l(None).map_err(|e| if is_root() { e } else {                // 8. advisory: a target L (a
  "none visible without root".into() }).and_then(|(p, ps)| { let a = abi(&ps)   // user sees none), its public
  .is_ok(); let m = format!("pid {p}, {} public probes: {}", ps.iter().filter(  // probes (19 in the new
  |s| is_pub(s)).count(), if a { "probe format ok" } else { NEED });            // format); none, several or
  if a { Ok(m) } else { Err(m) } })),                                           // an older format only WARN
 ("sched", "", || (["/sys/kernel/btf/vmlinux", "/proc/self/schedstat"].iter()   // 9. advisory: tsa and off read
  .all(|p| Path::new(p).exists()) && rd("/proc/kallsyms").is_some_and(|s| s     // run_delay (BTF-typed, kept
  .contains(" finish_task_switch"))).then(|| "BTF, schedstat, kprobe".into())   // with schedstat) at a kprobe
  .ok_or_else(|| "tsa, off need BTF, schedstat, finish_task_switch".into()))];  // on finish_task_switch
fn install_bt(file: Option<&str>) -> Res { let (sha, c) = (pin("sha256"),       // fetch, verify, extract pin
 Path::new(CACHE)); let (dst, stg) = (c.join(sha), c.join(format!(".{sha}.{}",  // target + per-pid stage
 std::process::id()))); er(fs::create_dir_all(c), CACHE)?; chm(c, 0o755)?;      // /var/cache/ltrace at 0755
 let _ = fs::remove_dir_all(&stg); er(fs::create_dir(&stg), "stage")?;          // clean stale stage, recreate
 let res = (|| -> Res { chm(&stg, 0o755)?; let img = stg.join("bt.AppImage");   // removed on any exit; img
  if let Some(s) = file { er(fs::copy(s, &img), s)?; } else { let (u, (b, a))   // offline setup FILE copy, or
   = (pin("url"), [("curl", &["-fsSL", "-o"][..]), ("wget", &["-qO"][..])]      // download with curl, else
    .into_iter().find_map(|(n, a)| on_path(n).map(|p| (p, a)))                  // wget, the first on PATH
    .ok_or("setup needs curl or wget")?); out(Command::new(b).args(a).arg(&img) // (neither: fail); a silent
    .arg(u)).ok_or_else(|| format!("download failed: {u}"))?; }                 // fetch, non-zero rc stops
  out(Command::new("sha256sum").arg(&img)).filter(|d| d.split_whitespace()      // verify digest before chmod
   .next() == Some(sha)).ok_or("checksum mismatch; nothing installed")?;        // exact pin sha256 required
  chm(&img, 0o755)?; out(Command::new(&img).arg("--appimage-extract")           // mark executable, extract
   .current_dir(&stg)).ok_or("extract failed; nothing installed")?;             // squashfs, output captured
  let _ = fs::remove_file(&img); gate(&stg.join(AP))?;                          // drop 195 MB img + gate
  if gate(&dst.join(AP)).is_err() { let _ = fs::remove_dir_all(&dst); }         // drop a broken tree first
  if let Err(e) = fs::rename(&stg, &dst) && gate(&dst.join(AP)).is_err()        // publish atomically or race
   { return Err(format!("install {}: {e}", dst.display())); }                   // lost and nothing there
  println!("ltrace: bpftrace {} ready at {}", pin("version"), dst.display());   // setup success banner
  Ok(()) })(); let _ = fs::remove_dir_all(&stg);                                // clean failed or raced stage
 if res.is_err() { let _ = fs::remove_dir(c); } res }                           // drop empty cache on error
fn setup(co: bool, file: Option<&str>) -> Res<ExitCode> { let mut rs = vec![];  // checks, then maybe install
 for &(nm, fx, f) in CHECKS { let (st, dt) = match f() { Ok(d) => d             // run every check: "WARN "
   .strip_prefix("WARN ").map_or(("PASS", d.clone()), |v| ("WARN", v.into())),  // detail is advisory, else
   Err(e) => (if fx.is_empty() { "WARN" } else { "FAIL" }, e) };                // a pass; no fix (L): warns
  println!("{st} {nm}: {dt}"); if st == "FAIL" { println!("  fix: {fx}"); }     // exact command under a FAIL
  rs.push((nm, st)); } let n = |s| rs.iter().filter(|r| r.1 == s).count();      // tally one status
 if !co && std::env::var_os("LTRACE_BPFTRACE").is_none() && [("root", "PASS"),  // install iff not --check, not
  ("os+arch", "PASS"), ("tools", "PASS"), ("cache", "PASS"), ("bpftrace",       // forced, root, linux, helpers
  "FAIL")].iter().all(|r| rs.contains(r)) { install_bt(file)?; println!(        // present, a safe cache and a
  "ltrace: checking again"); return setup(true, None); }                        // failed tracer; then again
 let (w, b, t) = (n("WARN"), n("FAIL"), CHECKS.len()); println!(                // the rows are the verdict;
  "{}: {}/{t} passed, {w} warn, {b} failing", if b > 0 { "not ready" } else {   // the tally, and rc 0 only
  "ready" }, t - w - b); Ok(ExitCode::from(u8::from(b > 0))) }                  // when no row failed
fn parse_args(a: &[&str]) -> Res<Cmd> { let pos = |s: &str, w| s.parse().ok()   // pure CLI grammar parser
  .filter(|&n| n > 0).ok_or_else(|| format!("invalid {w} '{s}'"));              // positive u32 (> 0) helper
 let bad = |x: &str| Err(format!("unexpected argument '{x}'"));                 // one extra-argument error
 match a { [] | ["-h" | "--help" | "help"] => return Ok(Cmd::Help(None)),       // usage, no root needed
  ["help", r] => return Ok(Cmd::Help(Some((*r).into()))),                       // how to read one recipe
  ["-V" | "--version"] => return Ok(Cmd::Ver),                                  // version + pin
  ["help", _, x, ..] | ["-h" | "--help" | "-V" | "--version", x, ..] =>         // nothing after these
   return bad(x), ["setup" | "--setup", rs @ ..] => return match rs {           // setup subcommand
   [] | ["--check"] => Ok(Cmd::Setup(!rs.is_empty(), None)),                    // --check never installs
   [f] if !f.starts_with('-') => Ok(Cmd::Setup(false, Some((*f).into()))),      // offline AppImage FILE
   [_, x, ..] | [x] => bad(x) }, ["svg" | "fold", _, x, ..] => return bad(x),   // bad flag/extra; one FILE;
  [c @ ("svg" | "fold"), f @ ..] => return Ok(Cmd::Flame(*c == "svg", f         // svg or fold, FILE or
   .first().map(|s| (*s).into()))), _ => {} } let (pd, rt) = match a.first() {  // stdin; PID?
  Some(tk) if !tk.is_empty() && tk.bytes().all(|b| b.is_ascii_digit()) =>       // all-digits token is PID
   (Some(pos(tk, "PID")?), &a[1..]), _ => (None, a) };                          // consume PID or auto-find
 match rt { ["list", r @ ..] => match r { [] | ["all"] => Ok(Cmd::List(pd,      // public or all probes; a
  !r.is_empty())), [.., x] => bad(x) }, [_, _, x, ..] => bad(x),                // bad modifier or extra arg
  [nm] => Ok(Cmd::Run(pd, (*nm).into(), None)),                                 // untimed recipe or FILE.bt
  [nm, sc] => Ok(Cmd::Run(pd, (*nm).into(), Some(pos(sc, "seconds")?))),        // time-boxed run
  [] => Err("missing recipe or command after PID".into()) } }                   // bare PID is incomplete
fn smp(pg: &str) -> bool { pg.lines().any(|l| ["profile:", "software:"]         // a sampler: bpftrace's -p
 .iter().any(|p| l.starts_with(p))) }                                           // would sample main alone
fn run(av: &[&str]) -> Res<ExitCode> { let mut so = std::io::stdout();          // parse before root check
 match parse_args(av)? { Cmd::Help(None) => help_all(&mut so),                  // usage needs no root
  Cmd::Help(Some(r)) => help_rec(&r, &mut so)?, Cmd::Ver => println!(           // nor recipe help, version
  "ltrace {} (bpftrace {})", env!("CARGO_PKG_VERSION"), pin("version")),        // version + pin on one line
  Cmd::Flame(sv, f) => flame::run(sv, f.as_deref())?, Cmd::Setup(co, f) =>      // fold/svg read text only;
   return setup(co, f.as_deref()), _ if !is_root() => return Err(format!(       // checks run unprivileged;
   "needs root: sudo ./ltrace {}", av.join(" "))), Cmd::List(pd, all) => {      // root guard: list and run
   let (p, ps) = pick_l(pd)?; for n in ps.iter().filter(|n| all || is_pub(n))   // list needs no bpftrace:
    { println!("usdt:/proc/{p}/exe:l:{n}"); } }                                 // public or all, sorted specs
  Cmd::Run(pd, nm, sec) => { let r = rec(&nm); let bd = match r { Some(r) =>    // recipe name: its embedded
   r.3.into(), None => er(fs::read_to_string(&nm), &format!(concat!("unknown",  // text; else FILE.bt on disk,
   " recipe or file '{}' (./ltrace help lists them)"), nm))? };                 // or say how to list them
   let ((bt, _), (p, ps)) = (find_bt()?, pick_l(pd)?); abi(&ps)?;               // gate tracer, locate L, ABI
   let pg = bd.replace("L_SCHED\n", SCHED).replace("L_WALK\n", WALK);           // shared blocks, then names:
   let fa = if pg.contains("L_FRAMES") { fr(p).unwrap_or(0) } else { 1 };       // the frame root (0: the walk
   let pg = pg.replace("L_BIN", &format!("/proc/{p}/exe")).replace("L_PID",     // labels [no frame root]), the
    &p.to_string()).replace("L_FRAMES", &fa.to_string());                       // memfd exe, the pid
   eprintln!("ltrace: {nm} on L {p}{}; Ctrl-C stops and prints", sec.map_or(    // run banner on stderr, with
    String::new(), |s| format!(" for {s}s"))); let mut c = tc(&bt, sec);        // the time box; a tested
   c.args(r.map(|_| "--no-warnings")).args(["-e", &pg]); if !smp(&pg) { c.args( // recipe is quiet; -p holds
    ["-p", &p.to_string()]); } let e = c.exec(); return Err(format!(            // probes to L; exec replaces
    "cannot run {:?}: {e}", c.get_program())); } } Ok(ExitCode::SUCCESS) }      // this process, or errs
fn main() -> ExitCode { let av: Vec<_> = std::env::args().skip(1).collect();    // entry point, one error site:
 run(&av.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_else(|e|     // borrowed slice for run;
  { eprintln!("ltrace: {e}"); ExitCode::FAILURE }) }                            // "ltrace: err", rc 1
#[cfg(test)] #[path = "../tests/unit.rs"] mod tests;                            // pure unit tests (no root)
