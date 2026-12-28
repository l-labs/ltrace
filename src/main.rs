//! ltrace: watch a running L through its built-in USDT probes (Linux x86-64).
//! Usage: sudo ./ltrace [PID] RECIPE [SEC] | list | support | setup | help | svg | fold
use std::{collections::BTreeSet, ffi::OsStr, env::consts::{ARCH, OS},           // probes; argv;
 process::{Command, ExitCode}, fs::{self, File, Permissions}, os::unix::{       // target; subcmds, exit status;
 fs::{FileExt, MetadataExt, PermissionsExt}, process::CommandExt}, path::{      // /proc, ELF; pread, ino/uid/mode;
 Path, PathBuf}}; type P = BTreeSet<String>; type O = Option<String>;           // exec; exe, tracer paths; aliases
type Res<T = ()> = Result<T, String>; type S = &'static str;                    // error string; static table text
type Rec = (S, S, S, S); type Chk = (S, S, fn() -> Res<String>);                // name/path/desc/.bt; name/fix/check
const PIN: S = include_str!("../BPFTRACE"); type V3 = (u32, u32, u32);          // single pin: ver, url, sha; a.b.c
const CACHE: S = "/var/cache/ltrace"; const AP: S = "squashfs-root/AppRun";     // root-owned cache; extracted runner
fn mn() -> V3 { parse_ver(pin("version")).expect("pin") }                       // floor = the pinned tracer version
fn ap() -> PathBuf { Path::new(CACHE).join(pin("sha256")).join(AP) }            // the pinned tracer's runner
macro_rules! recipes { ($(($n:expr,$s:expr,$d:expr),)*) => { &[$(($n,           // closed registry: name,
 concat!("recipes/", $s, ".bt"), $d, include_str!(concat!("../recipes/",        // recipes/STEM.bt, desc,
 $s, ".bt"))),)*] }; } const REC: &[Rec] = recipes![                            // embedded body; in menu order
("top","top","live 2s overview: evals, fns, heap, errors, pool, doors"),        // live 2s dashboard
("evals","eval_latency","which queries are slow (>50ms), latency by kind"),     // slow > 50 ms + histogram
("clients","workload","who is loading L: evals/s, busy ms, share by source"),   // stem workload still works
("conns","conns","who connects, over what, how long; churn, why closed"),       // conn__open, conn__close
("calls","function_time","which q fns eat time: self/incl us, latency"),        // q lambda self/incl, per call
("bangs","bangs","which -N! doors are hot or slow, by door and q fn"),          // bang__start/done
("errors","errors","hidden or storming errors (trapped too), by q stack"),      // raised + swallowed errors
("heap","heap","is memory growing: KB/s, by q stack and eval"),                 // heap__grow carries qstack
("leak","leak","large mappings L took and kept; works on a client too"),        // mmap/munmap paired, by address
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
fn gm(p: &str, s: &str) -> bool { let mut n = 0; p.split('*').enumerate()       // bpftrace 0.27.1's wildcard_match:
 .all(|(i, t)| s[n..].find(t).filter(|&j| i > 0 || j == 0).map(|j| n += j +     // each piece at its FIRST match, no
 t.len()).is_some()) && (p.ends_with('*') || n == s.len()) }                    // backtracking; anchored unless *
fn lack(g: &str, ps: &P) -> O { let (mut s, mut q) = (0, ' '); g.chars().map(   // the first probe g names
 |x| { let t = match (s, q, x) { (0, '/', '/') => 1, (0, '/', '*') => 2, (0, _, // (usdt:..:l:NAME, NAME a glob)
 '"') | (4, ..) => 3, (3, _, '\\') => 4, (1, _, '\n') | (2, '*', '/') | (3, _,  // outside comments (// and /* */)
 '"') => 0, _ => s }; q = if t == s { x } else { ' ' }; let y = if s + t == 0 { // and strings (states 1-4, blanked)
 x } else { ' ' }; s = t; y }).collect::<String>().split(":l:").skip(1)         // whose glob no probe of this L
 .filter_map(|t| t.split(|x: char| !"_*".contains(x) && !x.is_alphanumeric())   // matches; NAME ends at the first
 .next()).find(|n| !ps.iter().any(|p| gm(n, p))).map(Into::into) }              // char not in [A-Za-z0-9_*]; a quoted name reads as absent (write it unquoted), a -v2 tail or a provider-less usdt:BIN:name passes and bpftrace refuses it (README Limits)
fn inc(b: &str, q: &P) -> String { macro_rules! i { ($f:tt) => { include_str!(  // paste the blocks recipes name;
 concat!("../recipes/", $f, ".inc")) } } let o = |s,e| lack(s, q).map_or(s, |_| // X? the first when L has its
 e); [("L_LEAK?\n", o(i!("lkp"), i!("lkm"))), ("L_EVAL?\n", o(i!("eval"), "")), // probes, else the second: leak by
 ("L_CONN?\n", o(i!("conn"), "")), ("L_SCHED\n", i!("sched")), ("L_WALK\n", i!( // heap probe or mmap, heap's evals,
 "frames"))].iter().fold(b.to_string(), |b, &(k, v)| b.replace(k, v)) }         // conn's; tsa/off's, the walk last
const NEED: S = "this ltrace needs an L build with the new probe format";       // format refusal, setup WARN
#[derive(Debug, PartialEq)] enum Cmd { Help(O), Ver, Setup(bool, O), List(      // parsed CLI subcommand: check-only
 Option<u32>, bool), Run(Option<u32>, String, Option<u32>), Flame(bool, O),     // recipe runs, flame graphs
 Sup(Option<u32>, Option<u32>, bool), Dir(String) }                             // support: PID, SEC, with the CPU; a folder
fn er<T, E: std::fmt::Display>(r: Result<T, E>, w: &str) -> Res<T> {            // add context to io errors
 r.map_err(|e| format!("{w}: {e}")) }                                           // uniform "who: err" text
fn rd(p: &str) -> O { fs::read_to_string(p).ok() }                              // optional /proc or /boot read
fn out(c: &mut Command) -> O { c.output().ok().filter(|o|                       // child stdout iff rc 0
 o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into()) }       // stdin closed, output captured
fn chm(p: &Path, m: u32) -> Res {                                               // set exact unix file mode
 er(fs::set_permissions(p, Permissions::from_mode(m)), "chmod") }               // override process umask
fn is_pub(nm: &str) -> bool { concat!("eval function load read decode task ",   // true iff a public probe:
 "lock heap error mark bang conn").split(' ').any(|f| f == nm.split_once("__")  // its family (12; conn since
 .map_or(nm, |x| x.0)) }                                                        // 0.4.0) is the name before __
fn is_root() -> bool { fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) } // euid 0: /proc/self's owner
fn pin(k: &str) -> &'static str { PIN.lines().find_map(|l| { let mut w =        // parse key from BPFTRACE pin
 l.split_whitespace(); (w.next() == Some(k)).then(|| w.next())? }).expect(k) }  // skip # comments; tok 1 -> 2
fn rec(nm: &str) -> Option<&'static Rec> { REC.iter().find(|r| r.0 == nm        // by name, or file stem
 || r.1 == format!("recipes/{nm}.bt")) }                                        // workload = clients
fn help_all(w: &mut impl std::io::Write) { let _ = write!(w, concat!(           // <= 80-col usage + recipes:
  "ltrace: watch a running L live, via its built-in probes (Linux x86-64)",     // what it is, where; the run,
  ".\n  sudo ./ltrace [PID] RECIPE [SEC]   run a recipe below, or FILE.bt\n ",  // list and setup forms (with
  " sudo ./ltrace [PID] list [all]     the probes this L carries\n  sudo ",     // the pinned version), the
  "./ltrace [PID] support [SEC] [nocpu]  one file with what a debugger ",       // support file, the
  "needs\n  sudo ./ltrace support FOLDER  the same of an L that is gone",       // same without an L,
  "\n  sudo ",                                                                  // then the
  "./ltrace setup [FILE|--check] check host, install bpftrace {}\n  ./ltrace",  // flame graph forms and help
  " svg|fold [FILE]           a run's flame graph, or folded stacks\n  ./",     // (no root), the version
  "ltrace help [RECIPE] | -V        usage, how to read a recipe; version\n",    // form
  "PID: auto-picked if one L runs; else pass it (.z.i in L, or ps -ef).\nSEC:", // how to find the PID; SEC
  " stop and print (it counts the ~1 s attach); else Ctrl-C does.\nIn FILE.bt", // from launch; own scripts:
  " write L_BIN for the program path, L_PID for its pid. Type ./ltrace:\nsudo", // L_BIN, L_PID; sudo may
  " may find a distro ltrace first.\nrecipes, by method:\n"), pin("version"));  // first; {} is the pin; then the
 for r in REC { if let Some(g) = GRP.iter().find(|g| g.0 == r.0) { let _ =      // REC rows; a GRP heading
  writeln!(w, " {}", g.1); } let _ = writeln!(w, "  {:<10}{}", r.0, r.2); }     // opens each group; rows
 let _ = write!(w, concat!("flame graph: sudo ./ltrace cpu 10 | ./ltrace svg",  // generated, never copied; a
  " > cpu.svg\nfirst minute: errors 10, clients 10, then tsa 5\n")); }          // flame graph; first minute
fn help_rec(nm: &str, w: &mut impl std::io::Write) -> Res {                     // how to read one recipe
 let sup = &("support", "recipes/support.bt", "", support::BT);                 // support has a header too
 let r = rec(nm).or((nm == "support").then_some(sup)).ok_or_else(|| format!(    // unknown: list the names
  "unknown recipe '{nm}'; valid: {}",                                           // with every name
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
fn walk_notes(b: &[u8], out: &mut P) { let mut o = 0usize;                      // parse ELF SHT_NOTE section
 while let Some((ty, nm, dc, de)) = o.checked_add(12).and_then(|ns| {           // 12-byte Elf64_Nhdr, then
  let h = b.get(o..ns)?; let ne = ns.checked_add(r32(h, 0).try_into().ok()?)?;  // checked owner end,
  let ds = a4(ne)?; let de = ds.checked_add(r32(h, 4).try_into().ok()?)?;       // 4-aligned desc + desc end;
  Some((r32(h, 8), b.get(ns..ne)?, b.get(ds..de)?, de)) }) {                    // truncated note stops walk
  if ty == 3 && nm == b"stapsdt\0" && let Some(sv) = dc.get(24..)               // NT_STAPSDT + skip 3 u64s,
   .and_then(|r| { let mut w = r.split(|&b| b == 0).map(std::str::from_utf8);   // two NUL-ended UTF-8 names,
   let r = (w.next()?.ok()?, w.next()?.ok()?); w.next().map(|_| r) })           // provider and probe; neither
   && !sv.0.is_empty() && !sv.1.is_empty() { out.insert(format!("{}:{}",        // is empty: "l:error"
    sv.0, sv.1)); }                                                             // (the owner says which it wants)
  let Some(nx) = a4(de).filter(|&v| v > o) else { break }; o = nx; } }          // next 4-aligned note offset
fn secs(f: &File) -> Option<([u8; 64], Vec<u8>)> { let mut eh = [0u8; 64];      // Ehdr + section header table:
 f.read_exact_at(&mut eh, 0).ok()?; let (so, s) = (r64(&eh, 40), r32(&eh, 58)); // e_shoff; e_shentsize, e_shnum
 (eh.starts_with(b"\x7fELF\x02\x01") && so > 0 && s as u16 == 64 && (1..=4096)  // an ELF64 LE with 64-byte
  .contains(&(s >> 16))).then_some(())?; let mut sh = vec![0; (s >> 16) as      // headers, at most 4096 of
 usize * 64]; f.read_exact_at(&mut sh, so).ok()?; Some((eh, sh)) }              // them; else None: not read
fn sec(f: &File, s: &[u8]) -> Vec<u8> { let mut b = vec![0; usize::try_from(    // pread one section's bytes,
 r64(s, 32)).ok().filter(|&n| n <= 16 << 20).unwrap_or(0)];                     // at most 16 MiB; empty on
 if f.read_exact_at(&mut b, r64(s, 24)).is_err() { b.clear(); } b }             // a bad size or read
fn notes(f: &File) -> P { let mut out = BTreeSet::new();                        // all stapsdt notes of an ELF file:
 for s in secs(f).map(|x| x.1).unwrap_or_default().chunks_exact(64) { if r32(   // each SHT_NOTE (7)
  s, 4) == 7 { walk_notes(&sec(f, s), &mut out); } } out }                      // section, as provider:probe
fn elf_probes(f: &File) -> P { notes(f).iter().filter_map(|n| n.strip_prefix(   // L's own probes, provider l,
  "l:").map(Into::into)).collect() }                                            // by name
fn specs(y: &str, ns: &P, all: bool) -> Vec<String> { ns.iter().filter(|n| n    // file y's probes as a script names
  .strip_prefix("l:").map_or(!n.starts_with("lib") && !n.starts_with("rtld"),   // them: L's public ones, or all; a
  |n| all || is_pub(n))).map(|n| format!("usdt:{y}:{n}")).collect() }           // plugin's; not libc's or ld.so's
fn plugs(x: &str, p: u32, all: bool) -> Vec<String> { let d = format!(          // the same for each other file that L
  "/proc/{p}"); let mut seen = vec![fs::metadata(x).map_or(0, |m| m.ino())];    // p maps (a plugin), once a file, by
  rd(&format!("{d}/maps")).unwrap_or_default().lines().filter_map(|l| {         // inode; x, the image, is listed
  let w: Vec<_> = l.split_whitespace().collect(); let i = w.get(4)?.parse()     // already
  .ok()?; let y = w.get(5)?; if seen.contains(&i) { return None; } seen         // opened as mapped, by map_files:
  .push(i); let f = File::open(format!("{d}/map_files/{}", w[0])).ok()?;        // a replaced file too
  Some(specs(&format!("{d}/root{y}"), &notes(&f), all)) }).flatten()            // its path as L sees it
  .collect() }                                                                  // in the order of the maps
fn span(x: &str, p: u32) -> Option<(u64, u64)> { let (i, k) = (fs::metadata(x)  // [lo, hi): image x's maps in L p,
 .ok()?.ino(), fs::read_link(x).map(|k| k.display().to_string())); rd(&format!( // by inode and the path maps names
 "/proc/{p}/maps"))?.lines().filter_map(|l| { let w: Vec<_> = l                 // (x under /proc/PID/root; or x is
  .split_whitespace().collect(); let h = |s| u64::from_str_radix(s, 16); let    // a link, the exe or a map_files
  (a, b) = w.first()?.split_once('-')?; (w.get(4)?.parse() == Ok(i) && (x       // handle, whose text ends the line,
  .ends_with(*w.last()?) || k.iter().any(|k| l.ends_with(k)))).then(|| Some((   // " (deleted)" too), never the
  h(a).ok()?, h(b).ok()?)))? }).reduce(|a, b| (a.0, b.1)) }                     // device: overlayfs's can differ
fn fr(x: &str, p: u32) -> Option<u64> { let f = File::open(x).ok()?; let (eh,   // l_frames' address in image x of
 sh) = secs(&f)?; let hs = sh.chunks_exact(64); let ds = hs.clone().find(|s|    // L p, for the walk: no uaddr(),
  r32(s, 4) == 11)?; let (sy, st) = (sec(&f, ds), sec(&f, hs.clone().nth(r32(   // a sampler has no USDT; .dynsym
  ds, 40) as usize)?)); let v = r64(sy.chunks_exact(24).find(|e| st.get(r32(e,  // (11), its strings (sh_link):
  0) as usize..).is_some_and(|n| n.starts_with(b"l_frames\0")))?, 8); if le::<  // the symbol named l_frames, its
  2>(&eh, 16) == [2, 0] { Some(v) } else { span(x, p).map(|s| s.0 + v) } }      // value; ET_EXEC: as linked; else + the load base
fn img(p: u32) -> Res<(String, P)> { let d = format!("/proc/{p}"); let x =      // L p's image, its probes: the exe
 format!("{d}/exe"); let ps = elf_probes(&er(File::open(&x), &format!(          // when it carries eval__start (an
  "cannot read {x}"))?); if ps.contains("eval__start") { return Ok((x, ps)); }  // L, or a program linking it in);
 rd(&format!("{d}/maps")).unwrap_or_default().lines().find_map(|l| { let mut w  // else the first libl.so* or
  = l.split_whitespace(); let (r, f) = (w.next()?, w.nth(4)?); f.rsplit(['/',   // libembedl.so* it maps WITH L's
  ':']).next().filter(|b| b.starts_with("libl.so") || b.starts_with(            // probes (a client, an embedding
  "libembedl.so"))?; let m = format!("{d}/map_files/{r}"); let (y, f) = File    // host; lex's libl has none): the
  ::open(&m).map(|h| (m, h)).or_else(|_| { let q = format!("{d}/root{f}");      // mapped inode by map_files (a deleted
  File::open(&q).map(|h| (q, h)) }).ok()?; let q = elf_probes(&f); (!q          // or replaced file's too); its path only
  .is_empty()).then_some((y, q)) }).ok_or(format!("{p}: not an L")) }           // where that cannot be opened
fn pick_l(pd: Option<u32>) -> Res<(u32, String, P)> { let me = std::process     // explicit PID or auto-find: that
 ::id(); let ht: Vec<u32> = match pd { Some(p) => vec![p], None => er(fs::      // one; else skip self and keep
  read_dir("/proc"), "cannot read /proc")?.flatten().filter_map(|e| e           // the numeric /proc entries that
  .file_name().to_str()?.parse().ok()).filter(|&p| p != me && img(p).is_ok())   // are L (img; none: kthreads,
  .collect() }; match &ht[..] { [p] => img(*p).map(|(x, ps)| (*p, x, ps)),      // zombies); unique: its probes;
  [] => Err("no running L found: start one, or give its PID (.z.i)".into()), m  // none; several: list each PID
  => Err(format!("several L; give a PID:{}", m.iter().map(|p| format!(          // with its cmdline, NULs as
 "\n  {p}  {}", String::from_utf8_lossy(&fs::read(format!("/proc/{p}/cmdline")) // spaces; attach to none (/proc
  .unwrap_or_default()).replace('\0', " ").trim())).collect::<String>())) } }   // lists PIDs in order)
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
  "none visible without root".into() }).and_then(|(p, _, ps)| { let a = ps      // user sees none), its public
  .contains("bang__start") || !ps.contains("eval__start"); let m = format!(     // probes (21 in the new format:
  "pid {p}, {} public probes: {}", ps.iter().filter(|s| is_pub(s)).count(),     // l:bang__start; a client has no
  if a { "probe format ok" } else { NEED }); a.then(|| m.clone()).ok_or(m) })), // eval probes); else only WARN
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
   .current_dir(&stg)).ok_or("extract failed; nothing installed")?; let _ =     // squashfs, output captured;
 fs::remove_file(&img); gate(&stg.join(AP))?; let _ = gate(&dst.join(AP))       // drop 195 MB img + gate; drop
 .map_err(|_| fs::remove_dir_all(&dst)); if let Err(e) = fs::rename(&stg, &dst) // a broken tree first; publish
 && gate(&dst.join(AP)).is_err() { return Err(format!("install {}: {e}",        // atomically or race lost and
 dst.display())); } println!("ltrace: bpftrace {} ready at {}", pin("version"), // nothing there; setup success
 dst.display()); Ok(()) })(); let _ = fs::remove_dir_all(&stg);                 // banner; clean failed or raced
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
  .filter(|&n| n > 0).ok_or_else(|| format!("invalid {w} '{s}'")); let bad =    // positive u32 (> 0) helper; one
 |x: &str| Err(format!("unexpected argument '{x}'")); match a { [] | ["-h" |    // extra-argument error; usage, no
 "--help" | "help"] => return Ok(Cmd::Help(None)), ["help", r] => return        // root needed; how to read one
 Ok(Cmd::Help(Some((*r).into()))), ["-V" | "--version"] => return Ok(Cmd::Ver), // recipe; version + pin
  ["help", _, x, ..] | ["-h" | "--help" | "-V" | "--version", x, ..] =>         // nothing after these
   return bad(x), ["setup" | "--setup", rs @ ..] => return match rs {           // setup subcommand
   [] | ["--check"] => Ok(Cmd::Setup(!rs.is_empty(), None)),                    // --check never installs
   [f] if !f.starts_with('-') => Ok(Cmd::Setup(false, Some((*f).into()))),      // offline AppImage FILE
   [_, x, ..] | [x] => bad(x) }, ["svg" | "fold", _, x, ..] => return bad(x),   // bad flag/extra; one FILE;
  [c @ ("svg" | "fold"), f @ ..] => return Ok(Cmd::Flame(*c == "svg", f         // svg or fold, FILE or
   .first().map(|s| (*s).into()))), _ => {} } let (pd, rt) = match a.first() {  // stdin; PID?
  Some(tk) if !tk.is_empty() && tk.bytes().all(|b| b.is_ascii_digit()) =>       // all-digits token is PID
   (Some(pos(tk, "PID")?), &a[1..]), _ => (None, a) }; match rt { ["list", r @  // consume PID or auto-find; public
 ..] => match r { [] | ["all"] => Ok(Cmd::List(pd, !r.is_empty())), [.., x] =>  // or all probes; a bad modifier or
 bad(x) }, ["support", r @ ..] => { let c = r.last() != Some(&"nocpu");         // support: nocpu leaves the sampler
   match &r[..r.len() - usize::from(!c)] { [] => Ok(Cmd::Sup(pd, None, c)),     // out; SEC, or a folder of an L
    [d] if pd.is_none() && c && d.parse::<u32>().is_err() => Ok(Cmd::Dir((*d)   // that does not run
     .into())), [n] => Ok(Cmd::Sup(pd, Some(pos(n, "seconds")?), c)),           // (so a folder takes no PID)
    [_, x, ..] => bad(x) } }                                                    // one number, one folder
  [_, _, x, ..] => bad(x), [nm] => Ok(Cmd::Run(pd, (*nm).into(),                // extra arg; an untimed recipe or
 None)), [nm, sc] => Ok(Cmd::Run(pd, (*nm).into(), Some(pos(sc, "seconds")?))), // FILE.bt; a time-boxed run
  [] => Err("missing recipe or command after PID".into()) } }                   // bare PID is incomplete
fn old(ps: &P) -> Res { let o = ps.contains("eval__start")                      // the old probe format: evals, but no
 && !ps.contains("bang__start"); if o { Err(NEED.into()) } else { Ok(()) } }    // l:bang__start (a client has neither)
fn smp(pg: &str) -> bool { pg.lines().any(|l| ["profile:", "software:"]         // a sampler: bpftrace's -p
 .iter().any(|p| l.starts_with(p))) }                                           // would sample main alone
fn run(av: &[&str]) -> Res<ExitCode> { let mut so = std::io::stdout();          // parse before root check
 match parse_args(av)? { Cmd::Help(None) => help_all(&mut so),                  // usage needs no root
  Cmd::Help(Some(r)) => help_rec(&r, &mut so)?, Cmd::Ver => println!(           // nor recipe help, version
  "ltrace {} (bpftrace {})", env!("CARGO_PKG_VERSION"), pin("version")),        // version + pin on one line
  Cmd::Dir(d) => support::folder(&d)?,                                          // a folder: no L, no tracer, no root
  Cmd::Flame(sv, f) => flame::run(sv, f.as_deref())?, Cmd::Setup(co, f) =>      // fold/svg read text only;
   return setup(co, f.as_deref()), _ if !is_root() => return Err(format!(       // checks run unprivileged;
   "needs root: sudo ./ltrace {}", av.join(" "))), Cmd::List(pd, all) => {      // root guard: list and run
   let (p, x, ps) = pick_l(pd)?; let ns = ps.iter().map(|n| format!("l:{n}"))   // list needs no bpftrace: the image,
   .collect(); for n in specs(&x, &ns, all).iter().chain(&plugs(&x, p, all)) {  // then the plugins, sorted in each
   println!("{n}"); } }                                                         // file
  Cmd::Sup(pd, sec, cpu) => { let (p, x, ps) = pick_l(pd)?;                     // support, a runner of its own:
   support::run(p, &x, &ps, sec.unwrap_or(30).clamp(1, 300), cpu)?; }           // 30 s, at most 300
  Cmd::Run(pd, nm, sec) => { let bd = match rec(&nm) { Some(r) => r.3.into(),   // recipe name: its embedded text; else
   None => er(fs::read_to_string(&nm), &format!(concat!("unknown recipe or ",   // FILE.bt on disk, or say how to list
   "file '{}' (./ltrace help lists them)"), nm))? };                            // them;
   let ((bt, _), (p, x, ps)) = (find_bt()?, pick_l(pd)?); old(&ps)?;            // gate the tracer, locate L, its format;
   let (r, pg) = (rec(&nm), inc(&bd, &ps));                                     // quiet if tested; paste blocks; then
 if let Some(n) = lack(&pg, &ps) { return Err(format!(                          // a probe the program names that L
  "{nm} needs an L build with the {n} probe"));                                 // lacks is refused by name
 } let fa = pg.contains("L_FRAMES").then(|| fr(&x, p)).flatten().unwrap_or(0);  // a probe the program names that L
 let (lo, hi) = span(&x, p).or((!pg.contains("L_LO")).then_some((0, 0)))        // lacks (a recipe on L_LO needs
  .ok_or(format!("{x}: no range in its maps"))?; let pg = pg.replace("L_BIN",   // a span: 0 would read clean); names: image, pid,
 &x).replace("L_PID", &p.to_string()).replace("L_FRAMES", &fa.to_string())      // frame root (0: no root), the
 .replace("L_LO", &lo.to_string()).replace("L_HI", &hi.to_string());            // image's span (read only if used)
   eprintln!("ltrace: {nm} on L {p}{}; Ctrl-C stops and prints", sec.map_or(    // run banner on stderr, with
    String::new(), |s| format!(" for {s}s"))); let mut c = tc(&bt, sec);        // the time box; a tested
   c.args(r.map(|_| "--no-warnings")).args(["-e", &pg]); if !smp(&pg) { c.args( // recipe is quiet; -p holds
    ["-p", &p.to_string()]); } let e = c.exec(); return Err(format!(            // probes to L; exec replaces
    "cannot run {:?}: {e}", c.get_program())); } } Ok(ExitCode::SUCCESS) }      // this process, or errs
fn main() -> ExitCode { let av: Vec<_> = std::env::args().skip(1).collect();    // entry point, one error site:
 run(&av.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_else(|e|     // borrowed slice for run;
  { eprintln!("ltrace: {e}"); ExitCode::FAILURE }) }                            // "ltrace: err", rc 1
#[cfg(test)] #[path = "../tests/unit.rs"] mod tests; mod flame; mod mask;       // unit tests (no root); flame graphs;
mod card; mod support;                                                          // support: passwords out, /proc, the file
