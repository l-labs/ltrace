//! ltrace: watch a running L through its built-in USDT probes (Linux x86-64).
//! Usage: sudo ./ltrace [PID] RECIPE [SEC] | [PID] list [all] | setup | help
#![forbid(unsafe_code)] use std::collections::{BTreeSet, HashMap};              // no unsafe; probes, dev/ino
use std::env::consts::{ARCH, OS}; use std::process::{Command, ExitCode};        // target; subcmds, exit status
use std::ffi::{CStr, OsStr}; use std::fs::{self, File, Permissions};            // NUL-ended names, argv; /proc, ELF
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};                  // pread, dev/ino/uid/mode
use std::os::unix::process::CommandExt; use std::path::{Path, PathBuf};         // exec into bpftrace; exe, tracer paths
type Res<T = ()> = Result<T, String>; type S = &'static str;                    // error string; static table text
type Rec = (S, S, S, S); type Chk = (S, S, fn() -> Res<String>);                // name/path/desc/.bt; name/fix/check
const PIN: &str = include_str!("../BPFTRACE"); type V3 = (u32, u32, u32);       // single pin: ver, url, sha; a.b.c
const CACHE: &str = "/var/cache/ltrace";                                        // root-owned extracted cache
const AP: &str = "squashfs-root/AppRun";                                        // extracted AppImage runner
fn mn() -> V3 { parse_ver(pin("version")).expect("pin") }                       // floor = the pinned tracer version
const FAM: &str = concat!("eval function load read decode task lock ",          // 11 public LPT families:
 "heap error mark bang");                                                       // bang (-N! doors) is new in n21
macro_rules! recipes { ($(($n:expr,$s:expr,$d:expr),)*) => { &[$(($n,           // closed registry: name,
 concat!("recipes/", $s, ".bt"), $d, include_str!(concat!("../recipes/",        // recipes/STEM.bt, desc,
 $s, ".bt"))),)*] }; } const REC: &[Rec] = recipes![                            // embedded body; 11 recipes
("top","top","live 2s overview: evals, fns, heap, errors, pool, doors"),        // live 2s dashboard
("evals","eval_latency","which queries are slow (>50ms), latency by kind"),     // slow > 50 ms + histogram
("clients","workload","who is loading L: evals/s, busy ms, share by source"),   // stem workload still works
("calls","function_time",                                                       // q lambda self/incl time
 "which q functions eat time: self/incl us, calls, max"),                       // old calls + slow merged
("heap","heap","is memory growing: KB/s, by q stack and eval"),                 // heap__grow carries qstack
("decodes","decodes",                                                           // compressed-column decodes
 "compressed column decodes by codec; flags whole cols"),                       // whole columns alerted
("errors","errors",                                                             // raised + swallowed errors
 "hidden or storming errors (trapped too), by q stack"),                        // first-seen + 5s rate
("files","files","where \\l loads (self/incl) and file reads spend time"),      // \l loads and file reads
("pool","pool","is the -s N pool busy or skewed: busy %, skew, tasks"),         // worker pool busy and skew
("locks","locks","internal lock contention: waits, us, lock + q stack"),        // zero cost when uncontended
("bangs","bangs","which -N! doors are hot or slow, by door and q fn"),];        // bang__start/done, n21+
#[derive(Debug, PartialEq, Eq)] enum Cmd { Help(Option<String>), Ver,           // parsed CLI subcommand
 Setup(bool, Option<String>), List(Option<u32>, bool),                          // check-only + FILE; probes
 Run(Option<u32>, String, Option<u32>) }                                        // PID, recipe or FILE.bt, SEC
#[cold] #[inline(never)] fn fail(e: &dyn std::fmt::Display) -> ExitCode {       // single stderr format site
 eprintln!("ltrace: {e}"); ExitCode::FAILURE }                                  // uniform prefix, rc 1
fn er<T, E: std::fmt::Display>(r: Result<T, E>, w: &str) -> Res<T> {            // add context to io errors
 r.map_err(|e| format!("{w}: {e}")) }                                           // uniform "who: err" text
fn rd(p: &str) -> Option<String> { fs::read_to_string(p).ok() }                 // optional /proc or /boot read
fn out(c: &mut Command) -> Option<String> { c.output().ok().filter(|o|          // child stdout iff rc 0
 o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into()) }       // stdin closed, output captured
fn chm(p: &Path, m: u32) -> Res {                                               // set exact unix file mode
 er(fs::set_permissions(p, Permissions::from_mode(m)), "chmod") }               // override process umask
fn is_pub(nm: &str) -> bool {                                                   // true iff public LPT probe
 FAM.split(' ').any(|f| f == nm.split_once("__").map_or(nm, |x| x.0)) }         // family prefix before "__"
fn abi(ps: &BTreeSet<String>) -> Res { ps.contains("bang__start").then_some(()) // probe ABI gate: an n21+ L
 .ok_or_else(|| concat!("this ltrace needs an L with the new probe ABI (n21 ",  // has l:bang__start; refuse
 "or later); for lv4-beta-20261210-2 and earlier use ltrace 0.2.0").into()) }   // an older L, name 0.2.0
fn is_root() -> bool { rd("/proc/self/status").is_some_and(|s| s.lines().any(   // euid == 0 without unsafe
 |l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))) }      // Uid: real EFF saved fs
fn pin(k: &str) -> &'static str { PIN.lines().find_map(|l| { let mut w =        // parse key from BPFTRACE pin
 l.split_whitespace(); (w.next() == Some(k)).then(|| w.next())? }).expect(k) }  // skip # comments; tok 1 -> 2
fn rec(nm: &str) -> Option<&'static Rec> { REC.iter().find(|r| r.0 == nm        // by name, or file stem
 || r.1 == format!("recipes/{nm}.bt")) }                                        // workload = clients
fn parse_hdr(bd: &str) -> [Option<&str>; 3] { ["// ASKS:", "// READ:",          // ASKS, READ, COST values from
 "// COST:"].map(|k| bd.lines().take_while(|l| l.starts_with("//"))             // the leading // block only:
 .filter_map(|l| l.strip_prefix(k).map(str::trim).filter(|v| !v.is_empty()))    // trimmed, non-empty, and the
 .last()) }                                                                     // last one wins; else None
fn help_all(w: &mut impl std::io::Write) { let _ = write!(w, concat!(           // <= 80-col usage + recipes
  "ltrace: watch a running L live, via its built-in probes (Linux x86-64)",     // what it is, where
  ".\n  sudo ./ltrace [PID] RECIPE [SEC]   run a recipe below, or ",            // run form
  "FILE.bt\n  sudo ./ltrace [PID] list [all]     the probes this L ",           // list form
  "carries\n  sudo ./ltrace setup [FILE|--check] check host, install ",         // setup form
  "bpftrace {}\n  ./ltrace help [RECIPE]             usage, or how to read ",   // pinned version, help
  "one recipe\n  ./ltrace -V | --version            version and pinned ",       // version form
  "bpftrace\nPID: auto-picked if one L runs; else pass it (print .z.i in ",     // how to find the PID
  "L, or ps -ef).\nSEC stops and prints (it counts the ~1 s attach); else ",    // SEC from launch, own
  "Ctrl-C does. In\nFILE.bt write L_BIN where the program path goes. Type ",    // scripts: L_BIN, then the
  "./ltrace: sudo may\nfind a distro ltrace first.\nrecipes:\n"),               // distro ltrace; then the
  pin("version"));                                                              // REC rows
 for r in REC { let _ = writeln!(w, "  {:<10}{}", r.0, r.2); }                  // generated, never copied
 let _ = write!(w, concat!("examples:\n  sudo ./ltrace top 30            ",     // worked examples:
  "live overview for 30 seconds\n  sudo ./ltrace evals 15          slow ",      // dashboard, slow
  "queries and eval latency\n  sudo ./ltrace 3000417 calls 10  q function ",    // queries, explicit PID
  "time in L 3000417\nfirst time? run: sudo ./ltrace setup\n")); }              // onboarding hint
fn help_rec(nm: &str, w: &mut impl std::io::Write) -> Res {                     // how to read one recipe
 let r = rec(nm).ok_or_else(|| format!("unknown recipe '{nm}'; valid: {}",      // unknown: list the names
  REC.iter().map(|r| r.0).collect::<Vec<_>>().join(", ")))?;                    // in menu order
 let [ak, re, cs] = parse_hdr(r.3); let _ = write!(w, concat!(                  // the .bt header lines
  "{} ({})\nasks: {}\nread: {}\ncost: {}\nrun:  sudo ./ltrace {} 10  ",         // name, file, three tags
  "(no 10: Ctrl-C stops; PID first if several L)\n"), r.0, r.1,                 // timed example
  ak.unwrap_or(r.2), re.unwrap_or("-"), cs.unwrap_or("-"), r.0); Ok(()) }       // asks falls back to desc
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
fn elf_probes(f: &File) -> BTreeSet<String> { let (mut out, mut eh) =           // read only Ehdr + SHT_NOTE
 (BTreeSet::new(), [0u8; 64]); if f.read_exact_at(&mut eh, 0).is_err()          // 64-byte Elf64_Ehdr read
  || !eh.starts_with(b"\x7fELF\x02\x01") { return out; }                        // require ELF64 little-endian
 let (sho, shn) = (r64(&eh, 40), u16::from_le_bytes(le(&eh, 60)));              // e_shoff, e_shnum
 if sho == 0 || u16::from_le_bytes(le(&eh, 58)) != 64 || shn == 0 || shn > 4096 // e_shentsize == 64 + cap
  { return out; } let mut sh = vec![0; usize::from(shn) * 64];                  // section header table bytes
 if f.read_exact_at(&mut sh, sho).is_ok() { for sc in sh.chunks_exact(64) {     // inspect each Elf64_Shdr
  let (of, sz) = (r64(sc, 24), r64(sc, 32)); if r32(sc, 4) == 7                 // SHT_NOTE (7), offset, size
   && (1..=16 << 20).contains(&sz) && let Ok(ln) = usize::try_from(sz) {        // cap note read at 16 MiB
   let mut bf = vec![0; ln]; if f.read_exact_at(&mut bf, of).is_ok()            // pread section at sh_offset
    { walk_notes(&bf, &mut out); } } } } out }                                  // extract l:* stapsdt notes
fn pid_probes(p: u32) -> Res<BTreeSet<String>> { let d = format!("/proc/{p}");  // validate explicit PID is L
 if !Path::new(&d).exists() { return Err(format!("no process {p}")); }          // PID not running
 let x = format!("{d}/exe"); let ps = elf_probes(&er(File::open(&x),            // magic link reaches memfd
  &format!("cannot read {x}"))?); ps.contains("eval__start").then_some(ps)      // L always carries eval__start
  .ok_or_else(|| format!("process {p} has no L probes")) }                      // non-L binary error
fn pick_l(pd: Option<u32>) -> Res<(u32, BTreeSet<String>)> {                    // explicit PID or auto-find
 if let Some(p) = pd { return Ok((p, pid_probes(p)?)); }                        // user supplied explicit PID
 let (me, mut sn, mut ht) = (std::process::id(), HashMap::new(), vec![]);       // skip self, dedup (dev,ino)
 for en in er(fs::read_dir("/proc"), "cannot read /proc")?.flatten() {          // walk numeric /proc entries
  let Ok(p) = en.file_name().to_string_lossy().parse::<u32>() else {continue};  // numeric PID dir names only
  let xp = format!("/proc/{p}/exe");                                            // magic link reaches memfd
  if p > 0 && p != me && let Ok(md) = fs::metadata(&xp)                         // skip self, kthreads, zombie
   && *sn.entry((md.dev(), md.ino())).or_insert_with(|| File::open(&xp)         // scan each (dev,ino) once
    .is_ok_and(|f| elf_probes(&f).contains("eval__start"))) { ht.push(p); } }   // L carries l:eval__start
 ht.sort_unstable(); match ht.as_slice() { [p] => Ok((*p, pid_probes(*p)?)),    // unique L: load probe set
  [] => Err("no running L found: start one, or give its PID (.z.i)".into()),    // zero matches
  many => Err(many.iter().fold("several L processes; give a PID:".into(),       // multiple L: list cmdlines
   |ms: String, p| { let rw = fs::read(format!("/proc/{p}/cmdline"))            // NUL-separated argv bytes
    .unwrap_or_default(); ms + &format!("\n  {p}  {}", String::from_utf8_lossy( // indented PID + cmdline,
    &rw).replace('\0', " ").trim()) })) } }                                     // NULs as spaces; no attach
fn on_path(bin: &str) -> Option<PathBuf> {                                      // locate executable on PATH
 std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(bin)).find(   // search each PATH entry
  |p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)) }    // executable regular file
fn chk_c(opt: bool) -> Res<u32> { let (c, mut md) = (Path::new(CACHE), 0);      // cache owner/mode, -> mode
 let dr = c.join(pin("sha256")); let ap = dr.join(AP);                          // sha dir + AppRun
 for (i, p) in [c, dr.as_path(), ap.as_path()].into_iter().enumerate() {        // dir, dir, runner
  let m = match if i < 2 { fs::symlink_metadata(p) } else { fs::metadata(p) } { // no symlinked dirs
   Ok(m) => m, Err(e) if opt && e.kind() == std::io::ErrorKind::NotFound        // setup check: absent is ok
    => { if i == 0 { return Ok(0); } continue; }                                // no cache yet, or partial
   Err(e) => return Err(format!("unsafe cache {}: {e}", p.display())) };        // stat error fails closed
  md = if i == 0 { m.mode() } else { md }; if (i < 2 && !m.is_dir())            // keep dir mode; dirs are
   || m.uid() != 0 || m.mode() & 0o022 != 0 { return Err(format!(               // dirs, all root-owned,
   "unsafe cache {}: must be root-owned, no g/o+w", p.display())); } } Ok(md) } // not g/o+w; mode or 0
fn find_bt() -> Res<(PathBuf, V3)> {                                            // (tracer, version)
 if let Some(v) = std::env::var_os("LTRACE_BPFTRACE") {                         // 1. env override, no fallback
  if v.is_empty() { return Err("LTRACE_BPFTRACE is empty".into()); }            // empty override fails closed
  let p = PathBuf::from(v); return gate(&p).map(|g| (p, g)); }                  // must pass gate
 let a = Path::new(CACHE).join(pin("sha256")).join(AP);                         // 2. extracted pinned cache
 if a.exists() { chk_c(false)?; return gate(&a).map(|g| (a, g)) }               // present: no fallback
 let p = on_path("bpftrace").ok_or("no bpftrace: run  sudo ./ltrace setup")?;   // 3. distro bpftrace on PATH
 let g = gate(&p)?; Ok((p, g)) }                                                // distro tracer must pass gate
const CHECKS: &[Chk] = &[("os+arch",                                            // setup checks, all always run
 "use Linux x86-64 (macOS: DTrace, docs/PROBES.md)", || { let s =               // 1. the one supported target,
  format!("{OS} {ARCH}"); if s == "linux x86_64" { Ok(s) } else { Err(s) } }),  // fixed at compile time
 ("config", "use a kernel with CONFIG_UPROBE_EVENTS, CONFIG_BPF_SYSCALL",       // 2. kernel options
  || rd("/proc/sys/kernel/osrelease").and_then(|r| rd(&format!(                 // /boot/config-RELEASE,
  "/boot/config-{}", r.trim()))).or_else(|| [("zcat", &[][..]), ("gzip",        // else /proc/config.gz
  &["-dc"][..])].into_iter().find_map(|(b, a)| out(Command::new(b).args(a)      // via zcat or gzip -dc
  .arg("/proc/config.gz")).filter(|s| !s.is_empty()))).map_or_else(|| Ok(       // rc 0 and non-empty
  "WARN cannot verify (no kernel config found)".into()), |t| chk_cfg(&t))),     // unreadable: warn only
 ("root", "sudo ./ltrace setup", || is_root().then(|| "euid 0".into())          // 3. needed to attach
  .ok_or_else(|| "not root".into())),                                           // and to read /proc/PID/exe
 ("bpftrace", "sudo ./ltrace setup", || if !is_root() && Path::new(CACHE)       // 4. pinned or PATH tracer; a
  .join(pin("sha256")).join(AP).exists() && chk_c(true).is_ok() { Ok(           // plain user cannot run AppRun,
  "WARN pinned cache present (version check needs root)".into()) } else {       // so a safe cache is a WARN
  find_bt().map(|(p, v)| format!("v{}.{}.{} ({})", v.0, v.1, v.2, if p          // version + "pinned" or its path;
  .starts_with(CACHE) { "pinned".into() } else { p.display().to_string() }      // cut the path / the fix hint
  )).map_err(|e| e[..e.find(" of ").or_else(|| e.find(": run"))                 // from the error text
  .unwrap_or(e.len())].into()) }),                                              // (plain error out)
 ("bpf", "root, CAP_BPF+CAP_PERFMON+CAP_SYS_ADMIN (unshare), no lockdown", || { // 5. the tracer loads a program:
  if !is_root() { return Ok("WARN skipped (needs root)".into()); }              // loading needs root
  let (p, _) = find_bt().map_err(|_| "no usable bpftrace")?; let mut c =        // run 3 s, then SIGINT (no
  tc(&p, Some(3)); c.args(["-e", concat!("BEGIN { @a[1] = sum(2); for ($i",     // exit()): sum(), a range
  " : 0..2) { @t = sum($i); } printf(\"ok %d\\n\", (int64)@a[1] + ",            // loop, a per-CPU read in
  "(int64)@t); clear(@a); clear(@t); }")]); out(&mut c).filter(|s|              // kernel; prints "ok 3"
  s.contains("ok 3")).map(|_| "loads+runs sum, per-CPU read, loop (not attach)" // rc 0 and the marker; attach
  .into()).ok_or_else(|| "bpftrace cannot load a program".into()) }),           // is first proven by a recipe
 ("tools", "install coreutils, util-linux and curl (or wget)", || {             // 6. helpers setup/run use
  let dl = ["curl", "wget"].into_iter().find(|t| on_path(t).is_some());         // either downloader
  let ms: Vec<_> = ["unshare", "timeout", "sha256sum"].into_iter().filter(|t|   // util-linux, coreutils
   on_path(t).is_none()).chain(dl.is_none().then_some("curl")).collect();       // names not on PATH
  ms.is_empty().then(|| format!("unshare, timeout, sha256sum, {}",              // all found,
   dl.unwrap_or_default())).ok_or_else(|| ms.join(", ") + " missing") }),       // or list missing
 ("cache", concat!("sudo chown -R root:root /var/cache/ltrace && sudo ",        // 7. root-owned cache
  "chmod -R go-w /var/cache/ltrace"), || chk_c(true).map(|m| match m {          // exact repair command
  0 => "no cache yet".into(), m => format!("{CACHE} mode {:o}", m & 0o777) })), // absent is fine
 ("L", "", || match pick_l(None) { Ok((p, ps)) => { let a = abi(&ps).is_ok();   // 8. advisory: a target L,
  let m = format!("pid {p} ({} public probes, probe ABI {})", ps.iter().filter( // its public probes (19 on
  |s| is_pub(s)).count(), if a { "n21+" } else { "old: use ltrace 0.2.0" });    // n21+) and its probe ABI;
  if a { Ok(m) } else { Err(m) } }                                              // an old ABI only WARNs
  Err(e) if e.starts_with("several") => Err("several; pass a PID".into()),      // ambiguous target
  Err(_) if !is_root() => Err("none visible without root".into()),              // others' exe needs root
  Err(_) => Err("none running (start L, or pass its PID: .z.i)".into()) })];    // nothing to attach to
fn install_bt(file: Option<&str>) -> Res { let (sha, c) = (pin("sha256"),       // fetch, verify, extract pin
 Path::new(CACHE)); let (dst, stg) = (c.join(sha), c.join(format!(".{sha}.{}",  // target + per-pid stage
 std::process::id()))); er(fs::create_dir_all(c), CACHE)?; chm(c, 0o755)?;      // /var/cache/ltrace at 0755
 let _ = fs::remove_dir_all(&stg); er(fs::create_dir(&stg), "stage")?;          // clean stale stage, recreate
 let res = (|| -> Res { chm(&stg, 0o755)?; let img = stg.join("bt.AppImage");   // removed on any exit; img
  if let Some(s) = file { er(fs::copy(s, &img), s)?; } else {                   // offline setup FILE copy
   let (b, a) = [("curl", &["-fsSL", "-o"][..]), ("wget", &["-qO"][..])]        // prefer curl, else wget
    .into_iter().find_map(|(n, a)| on_path(n).map(|p| (p, a)))                  // first one on PATH
    .ok_or("setup needs curl or wget")?; let u = pin("url");                    // neither: fail
   er(Command::new(b).args(a).arg(&img).arg(u).status(), u)?.success()          // fail-fast silent download
    .then_some(()).ok_or_else(|| format!("download failed: {u}"))?; }           // non-zero rc stops here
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
 for &(nm, fx, f) in CHECKS { let (st, dt) = match f() {                        // run every check
   Ok(d) => d.strip_prefix("WARN ").map(str::to_owned)                          // "WARN " detail: advisory
    .map_or(("PASS", d), |v| ("WARN", v)),                                      // else a pass
   Err(e) => (if fx.is_empty() { "WARN" } else { "FAIL" }, e) };                // no fix (L): fail only warns
  println!("{st} {nm}: {dt}"); if st == "FAIL" { println!("  fix: {fx}"); }     // exact command under a FAIL
  rs.push((nm, st)); } let n = |s| rs.iter().filter(|r| r.1 == s).count();      // tally one status
 let ok = !co && std::env::var_os("LTRACE_BPFTRACE").is_none() && [("root",     // install iff not --check, not
  "PASS"), ("os+arch", "PASS"), ("tools", "PASS"), ("cache", "PASS"),           // forced, root, linux, helpers
  ("bpftrace", "FAIL")].iter().all(|r| rs.contains(r)); if ok {                 // present, a safe cache and a
  install_bt(file)?; println!("ltrace: checking again");                        // failed tracer: install, then
  return setup(true, None); }                                                   // every row again
 let (wn, bad) = (n("WARN"), n("FAIL")); if bad > 0 {                           // the rows are the verdict
  println!("not ready: {bad} failing"); } else { println!("ready: {}/{}{}",     // rc 1, no extra error; or
  CHECKS.len() - wn, CHECKS.len(), if wn > 0 { format!(" ({wn} warn)") }        // all required passed, with
  else { String::new() }); } Ok(ExitCode::from(u8::from(bad > 0))) }            // advisory count; rc 0 iff ok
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
   [_, x, ..] | [x] => bad(x) }, _ => {} } let (pd, rt) = match a.first() {     // bad flag/extra; PID?
  Some(tk) if !tk.is_empty() && tk.bytes().all(|b| b.is_ascii_digit()) =>       // all-digits token is PID
   (Some(pos(tk, "PID")?), &a[1..]), _ => (None, a) };                          // consume PID or auto-find
 match rt { ["list"] => Ok(Cmd::List(pd, false)), ["list", "all"] =>            // public or all probes
  Ok(Cmd::List(pd, true)), ["list", "all", x, ..] | ["list", x, ..] |           // bad modifier or extra arg
  [_, _, x, ..] => bad(x), [nm] => Ok(Cmd::Run(pd, (*nm).into(), None)),        // untimed recipe or FILE.bt
  [nm, sc] => Ok(Cmd::Run(pd, (*nm).into(), Some(pos(sc, "seconds")?))),        // time-boxed run
  [] => Err("missing recipe or command after PID".into()) } }                   // bare PID is incomplete
fn run(av: &[&str]) -> Res<ExitCode> { let mut so = std::io::stdout();          // parse before root check
 match parse_args(av)? { Cmd::Help(None) => help_all(&mut so),                  // usage needs no root
  Cmd::Help(Some(r)) => help_rec(&r, &mut so)?, Cmd::Ver => println!(           // nor recipe help, version
  "ltrace {} (bpftrace {})", env!("CARGO_PKG_VERSION"), pin("version")),        // version + pin on one line
  Cmd::Setup(co, f) => return setup(co, f.as_deref()),                          // checks run unprivileged
  _ if !is_root() => return Err(format!("needs root: sudo ./ltrace {}",         // root guard: list and run
   av.join(" "))), Cmd::List(pd, all) => { let (p, ps) = pick_l(pd)?;           // list needs no bpftrace
   for n in ps.iter().filter(|n| all || is_pub(n)) {                            // public, or every probe
    println!("usdt:/proc/{p}/exe:l:{n}"); } }                                   // emit sorted usdt specs
  Cmd::Run(pd, nm, sec) => { let bd = rec(&nm).map_or_else(||                   // recipe name, or FILE.bt
   if Path::new(&nm).exists() { er(fs::read_to_string(&nm), &nm) } else {       // custom .bt file on disk
    help_all(&mut std::io::stderr());                                           // unknown: usage on stderr
    Err(format!("unknown recipe or file '{nm}'")) }, |r| Ok(r.3.into()))?;      // embedded recipe text
   let ((bt, _), (p, ps)) = (find_bt()?, pick_l(pd)?); abi(&ps)?;               // gate tracer, locate L, ABI
   let pg = bd.replace("L_BIN", &format!("/proc/{p}/exe"));                     // bind the memfd exe
   let dr = sec.map_or_else(String::new, |s| format!(" for {s}s"));             // optional time-box suffix
   eprintln!("ltrace: {nm} on L {p}{dr}; Ctrl-C stops and prints");             // run banner on stderr
   let mut c = tc(&bt, sec); let e = c.args(["-e", &pg, "-p",                   // inline script + target PID,
    &p.to_string()]).exec(); return Err(format!("cannot run {}: {e}",           // replace this process; exec
    Path::new(c.get_program()).display())); } } Ok(ExitCode::SUCCESS) }         // returns only on error
fn main() -> ExitCode { let av: Vec<_> = std::env::args().skip(1).collect();    // entry point: single fail
 let rf: Vec<_> = av.iter().map(String::as_str).collect();                      // borrowed slice for run
 run(&rf).unwrap_or_else(|e| fail(&e)) }                                        // route Err through fail
#[cfg(test)] mod tests { use super::*; use Cmd::*;                              // pure unit tests (no root)
 #[test] fn cli_parses_commands_and_rejects_bad_pid_seconds_and_extras() {      // every CLI form
  for (av, ex) in [(&[][..], Help(None)), (&["-h"], Help(None)),                // usage spellings,
   (&["help", "evals"], Help(Some("evals".into()))), (&["--version"], Ver),     // recipe help, version
   (&["setup"], Setup(false, None)), (&["--setup", "--check"], Setup(true,      // setup, check only
   None)), (&["setup", "/a"], Setup(false, Some("/a".into()))), (&["list"],     // offline FILE,
   List(None, false)), (&["42", "list", "all"], List(Some(42), true)),          // auto + PID list
   (&["42", "evals", "10"], Run(Some(42), "evals".into(), Some(10)))]           // timed run with PID
   { assert_eq!(parse_args(av), Ok(ex)); }                                      // each valid form
  for bd in [&["0", "list"][..], &["evals", "0"], &["evals", "5", "x"],         // PID 0, SEC 0, extra arg
   &["setup", "a", "b"], &["setup", "--check", "/a"], &["setup", "--x"],        // bad setup forms
   &["help", "a", "b"], &["-h", "x"], &["42", "list", "x"], &["42"]]            // bad help/list, bare PID
   { assert!(parse_args(bd).is_err(), "{bd:?}"); } }                            // each bad form refused
 #[test] fn version_floor_and_config_lines_are_exact() {                        // parse_ver, chk_cfg
  assert!(parse_ver("bpftrace 0.20.2").unwrap() < mn() && ["0.23.3", "0.24.1",  // older tracers fail the gate;
   "v0.26.1"].iter().all(|s| parse_ver(s).unwrap() < mn()) && ["v0.27.1",       // everything below the pin;
   "bpftrace v0.27.1-dirty", "0.28", "0.27.5-1ubuntu1"].iter().all(|s|          // the pin and above pass;
   parse_ver(s).unwrap() >= mn()) && ["", "garbage", "v1", "1.x", "v.2.3",      // malformed ones yield
   "1.2.3.4"].iter().all(|s| parse_ver(s).is_none())                            // None
   && chk_cfg("CONFIG_UPROBE_EVENTS=y\nCONFIG_BPF_SYSCALL=y\n").is_ok());       // options =y pass
  for s in ["# CONFIG_UPROBE_EVENTS is not set\nCONFIG_BPF_SYSCALL=y",          // commented out,
   "CONFIG_UPROBE_EVENTS=y\nCONFIG_BPF_SYSCALL=n",                              // =n,
   "FOO_CONFIG_UPROBE_EVENTS=y\nCONFIG_BPF_SYSCALL=y"] {                        // or a prefix mismatch
   assert!(chk_cfg(s).is_err(), "{s}"); } }                                     // each fails
 #[test] fn header_parser_and_recipe_help_read_asks_read_cost() {               // parse_hdr + help_rec
  let b = "// ASKS: q?\n// READ: r.\n// COST: c.\nusdt:x\n// ASKS: no";         // tags after code ignored
  assert_eq!(parse_hdr(b), [Some("q?"), Some("r."), Some("c.")]);               // all three parsed
  assert_eq!(parse_hdr("// ASKS: \n"), [None; 3]); let mut o = vec![];          // empty value is None
  assert!(help_rec("evals", &mut o).is_ok()                                     // known recipe prints
   && String::from_utf8_lossy(&o).lines().all(|l| l.len() <= 80)                // in 80 cols, from
   && o.starts_with(b"evals (recipes/eval_latency.bt)\nasks: Which"));          // its .bt header
  assert!(help_rec("nope", &mut o).unwrap_err().contains("locks, bangs")); }    // unknown lists names
 #[test] fn note_walker_keeps_only_complete_l_provider_probes() {               // ELF SHT_NOTE walker
  let (mut b, mut gt) = (Vec::new(), BTreeSet::new());                          // hand-built SHT_NOTE blob
  let mut add = |pv: &[u8], pr: &[u8]| { let mut d = vec![0; 24];               // append one stapsdt note
   for s in [pv, pr] { d.extend(s); d.push(0); } let n = d.len().try_into();    // provider + probe C strings
   for x in [8u32, n.unwrap(), 3] { b.extend(x.to_le_bytes()); }                // namesz=8, descsz, type=3
   b.extend(b"stapsdt\0"); b.extend(&d); b.resize((b.len() + 3) & !3, 0); };    // 8B name + 4-aligned desc
  add(b"ll", b"x"); add(b"l", b"error"); add(b"l", b"eval__start");             // foreign + two valid l notes
  b.extend([8,0,0,0,40,0,0,0,3,0,0,0,b's',b't']); walk_notes(&b, &mut gt);      // truncated note + walk
  assert_eq!(gt, ["error", "eval__start"].map(str::to_owned).into()); }         // foreign + truncated dropped
 #[test] fn family_filter_accepts_nineteen_public_probes_and_gates_abi() {      // FAM public filter + abi
  let p: BTreeSet<String> = concat!("eval__start eval__done function__entry ",  // eval + function
   "function__return load__start load__done read__start read__done ",           // function + load + read
   "decode__start decode__done task__start task__done lock__wait__start ",      // decode + task + lock
   "lock__wait__done heap__grow error mark bang__start bang__done").split(' ')  // lock, heap, error, mark,
   .map(str::to_owned).collect(); assert!(p.len() == 19 && abi(&p).is_ok()      // bang: all 19, the n21 set
   && p.iter().all(|s| is_pub(s)) && !is_pub("wt_rng_slice")                    // passes the gate, internal
   && abi(&[].into()).unwrap_err().contains("ltrace 0.2.0")); }                 // hidden, an old L refused
 #[test] fn recipe_table_is_unique_with_headers_and_fits_sixty_chars() {        // REC + pin invariants
  let mut ns = BTreeSet::new(); assert!(pin("sha256").len() == 64               // unique set + hex sha256 pin
   && pin("version").starts_with('v') && pin("url").starts_with("https://"));   // version + url pin keys
  for &(n, _, d, bd) in REC { assert!(ns.insert(n) && bd.contains("L_BIN")      // unique name + L_BIN token
   && d.len() <= 60 && bd.lines().zip(["// ASKS: ", "// READ: ", "// COST: "])  // desc fits help; tags
   .all(|(l, t)| l.starts_with(t) && l.len() <= 72) && parse_hdr(bd).iter()     // open the .bt, <= 72
   .all(Option::is_some), "{n}"); } assert!(rec("workload").is_some()); } }     // non-empty; stem alias
