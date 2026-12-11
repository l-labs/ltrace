//! ltrace: watch a running L through its built-in probes.
//! Usage: sudo ./ltrace [PID] RECIPE [SECONDS] | [PID] list [all] | setup [FILE]

#![forbid(unsafe_code)]                                                         // std only, no FFI or unsafe
use std::collections::{BTreeSet, HashMap};                                      // sorted probes, dev/ino map
use std::fmt::{self, Write as _};                                               // error display, string build
use std::fs::{self, File, Permissions};                                         // /proc, ELF, cache staging
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};                  // pread, dev/ino/uid/mode
use std::os::unix::process::CommandExt;                                         // exec into bpftrace/timeout
use std::path::{Path, PathBuf};                                                 // exe and tracer paths
use std::process::{self, Command, ExitCode, Stdio};                             // pid, subcmds, exit status
type Res<T = ()> = Result<T, String>;                                           // single error string type
const PIN: &str = include_str!("../BPFTRACE");                                  // single pin: ver, url, sha
const CACHE: &str = "/var/cache/ltrace";                                        // root-owned extracted cache
const AP: &str = "squashfs-root/AppRun";                                        // extracted AppImage runner
const MIN: (u32, u32, u32) = (0, 23, 3);                                        // older drops count()/sum()
const FAM: &str = "eval function load read decode task lock heap error mark";   // 10 public LPT families
macro_rules! recipes { ($(($n:expr,$p:expr,$d:expr),)*) => {                    // closed recipe registry
 &[$(($n, $p, $d, include_str!(concat!("../", $p))),)*] }; }                    // single include_str! site
const REC: &[(&str, &str, &str, &str)] = recipes![                              // 11 embedded recipes
("evals","recipes/eval_latency.bt",                                             // eval hist + slow > 50 ms
 "evaluation latency by kind; text of each over 50ms"),                         // <= 50 chars for help row
("workload","recipes/workload.bt","evaluations per second by handle and kind"), // evals/s by handle and kind
("calls","recipes/function_time.bt",                                            // q lambda incl/excl time
 "q function calls, inclusive and exclusive time"),                             // function call profiling
("slow","recipes/fn_latency.bt","q function latency histogram, mean, max"),     // per-fn latency distribution
("errors","recipes/errors.bt","every error, trapped or not, and where"),        // raised + swallowed errors
("heap","recipes/heap.bt","heap growth and the function responsible"),          // chunks + large blocks
("files","recipes/files.bt","\\l load and file read time by path"),             // script/db load + file reads
("decodes","recipes/decodes.bt",                                                // compressed-column decodes
 "compressed-column decodes; whole columns flagged"),                           // flags whole-column decode
("pool","recipes/pool.bt","worker tasks, lanes and busy time by slot"),         // pool utilisation + skew
("locks","recipes/locks.bt","contended lock waits by lock"),                    // fires only on contention
("timers","recipes/mytimers.bt",".z.tick/.z.tock and .dbg.probe phases"),];     // user mark phases per thread
#[derive(Debug, PartialEq, Eq)] enum Cmd { Help, Ver, Setup(Option<String>),    // parsed CLI subcommand
 List(Option<u32>, bool), Run(Option<u32>, String, Option<u32>) }               // list or run on target L
#[cold] #[inline(never)] fn fail(e: &dyn fmt::Display) -> ExitCode {            // single stderr format site
 eprintln!("ltrace: {e}"); ExitCode::FAILURE }                                  // uniform prefix, rc 1
fn er<T, E: fmt::Display>(r: Result<T, E>, w: &str) -> Res<T> {                 // add context to io errors
 r.map_err(|e| format!("{w}: {e}")) }                                           // uniform "who: err" text
fn ok(c: &mut Command) -> bool { c.status().is_ok_and(|s| s.success()) }        // run child and check rc 0
fn chm(p: &Path, m: u32) -> Res {                                               // set exact unix file mode
 er(fs::set_permissions(p, Permissions::from_mode(m)), "chmod") }               // override process umask
fn is_pub(nm: &str) -> bool {                                                   // true iff public LPT probe
 FAM.split(' ').any(|f| f == nm.split_once("__").map_or(nm, |x| x.0)) }         // family prefix before "__"
fn is_root() -> bool { fs::read_to_string("/proc/self/status").is_ok_and(|s|    // euid == 0 without unsafe
 s.lines().find_map(|l| l.strip_prefix("Uid:"))                                 // real, eff, saved, fs uids
  .and_then(|v| v.split_whitespace().nth(1)) == Some("0")) }                    // field 2 is effective uid
fn pin(k: &str) -> &'static str { PIN.lines().find_map(|l| { let mut w =        // parse key from BPFTRACE pin
 l.split_whitespace(); (w.next() == Some(k)).then(|| w.next())? }).expect(k) }  // skip # comments; tok 1 -> 2
fn help(w: &mut impl std::io::Write) { let _ = write!(w, concat!(               // <= 80-col usage + recipes
 "ltrace: watch a running L through its built-in probes.\n  sudo ./ltrace ",    // summary + run prefix
 "[PID] RECIPE [SECONDS]   a recipe below, or your FILE.bt\n  sudo ./ltrace ",  // run + list prefix
 "[PID] list [all]         the probes this L carries\n  sudo ./ltrace setup ",  // list + setup prefix
 "[FILE]             install the tested bpftrace ({})\nPID: needed only when ", // setup + pin version
 "several L run (L says it: .z.i). SECONDS: stop and\nprint after that long; ", // PID + SECONDS note
 "otherwise Ctrl-C prints. In FILE.bt write L_BIN\nwhere the program path ",    // Ctrl-C + L_BIN note
 "goes. Use ./ltrace: sudo may find a distro ltrace.\nrecipes:\n"),             // distro ltrace warning
 pin("version")); for r in REC { let _ = writeln!(w,"  {:<10}{}",r.0,r.2); } }  // generated recipe rows
fn parse_ver(tx: &str) -> Option<(u32, u32, u32)> { tx.split_whitespace()       // first v?D+.D+(.D+)? token
 .find_map(|tk| { let mut it = tk.strip_prefix('v').unwrap_or(tk)               // strip optional leading v
  .split(|ch: char| !ch.is_ascii_digit() && ch != '.').next()?.split('.');      // drop -dirty/-1ubuntu1 tail
  let v = (it.next()?.parse().ok()?, it.next()?.parse().ok()?,                  // require major and minor
   it.next().map_or(Some(0), |px| px.parse().ok())?);                           // missing patch defaults to 0
  it.next().is_none().then_some(v) }) }                                         // reject 4+ dot components
fn gate(bt: &Path, un: bool) -> Res { let mut c = Command::new(if un            // check --version >= 0.23.3
  { Path::new("unshare") } else { bt });                                        // wrap AppRun in mount ns
 if un { c.args(["--mount", "--propagation", "private"]).arg(bt); }             // isolate AppRun tmpfs mount
 let bd = || format!("cannot read the bpftrace version of {}", bt.display());   // shared gate error text
 let v = c.arg("--version").env("APPIMAGE_EXTRACT_AND_RUN", "1").output().ok()  // FUSE-free AppImage fallback
  .filter(|o| o.status.success()).and_then(|o| parse_ver(                       // require rc 0 + valid ver
   &String::from_utf8_lossy(&o.stdout))).ok_or_else(bd)?;                       // parse stdout version line
 if v < MIN { return Err(format!(concat!("bpftrace {}.{}.{} is too old ",       // refuse < 0.23.3 pre-attach
  "(need 0.23.3): run  sudo ./ltrace setup"), v.0, v.1, v.2)); } Ok(()) }       // setup hint; gate passed
fn a4(x: usize) -> Option<usize> { x.checked_add(3).map(|v| v & !3) }           // 4-byte ELF note alignment
fn le<const N: usize>(b: &[u8], i: usize) -> [u8; N] {                          // panic-free LE slice copy
 b.get(i..i + N).and_then(|s| s.try_into().ok()).unwrap_or([0; N]) }            // zero if slice too short
fn r32(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(le(b, i)) }              // decode LE u32 at offset i
fn r64(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(le(b, i)) }              // decode LE u64 at offset i
fn walk_notes(b: &[u8], out: &mut BTreeSet<String>) { let mut o = 0usize;       // parse ELF SHT_NOTE section
 while let Some(h) = o.checked_add(12).and_then(|e| b.get(o..e)) {              // 12-byte Elf64_Nhdr
  let Some((nm, dc, de)) = o.checked_add(12).and_then(|ns| {                    // checked note slice bounds
   let ne = ns.checked_add(r32(h, 0).try_into().ok()?)?; let ds = a4(ne)?;      // owner end, 4-aligned desc
   let de = ds.checked_add(r32(h, 4).try_into().ok()?)?;                        // desc end; stop on overflow
   Some((b.get(ns..ne)?, b.get(ds..de)?, de)) }) else { break };                // truncated note stops walk
  if r32(h, 8) == 3 && nm == b"stapsdt\0" && let Some(rt) = dc.get(24..)        // NT_STAPSDT + skip 3 u64s
   .and_then(|r| r.strip_prefix(b"l\0")) && let Some(z) = rt.iter().position(   // require provider "l\0"
   |&c| c == 0) && z > 0 && let Ok(sv) = std::str::from_utf8(&rt[..z])          // non-empty NUL-ended probe
   { out.insert(sv.into()); }                                                   // store UTF-8 probe name
  let Some(nx) = a4(de).filter(|&v| v > o) else { break }; o = nx; } }          // next 4-aligned note offset
fn elf_probes(f: &File) -> BTreeSet<String> { let (mut out, mut eh) =           // read only Ehdr + SHT_NOTE
 (BTreeSet::new(), [0u8; 64]); if f.read_exact_at(&mut eh, 0).is_err()          // 64-byte Elf64_Ehdr read
  || &eh[0..4] != b"\x7fELF" || eh[4] != 2 || eh[5] != 1 { return out; }        // require ELF64 little-endian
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
 let (me, mut sn, mut ht) = (process::id(), HashMap::new(), Vec::new());        // skip self, dedup (dev,ino)
 for en in er(fs::read_dir("/proc"), "cannot read /proc")?.flatten() {          // walk numeric /proc entries
  let Ok(p) = en.file_name().to_string_lossy().parse::<u32>() else {continue};  // numeric PID dir names only
  let xp = format!("/proc/{p}/exe");                                            // magic link reaches memfd
  if p > 0 && p != me && let Ok(md) = fs::metadata(&xp)                         // skip self, kthreads, zombie
   && *sn.entry((md.dev(), md.ino())).or_insert_with(|| File::open(&xp)         // scan each (dev,ino) once
    .is_ok_and(|f| elf_probes(&f).contains("eval__start"))) { ht.push(p); } }   // L carries l:eval__start
 ht.sort_unstable(); match ht.as_slice() {                                      // require unique L target
  [] => Err("no running L found: start one, or give its PID (.z.i)".into()),    // zero matches
  [p] => Ok((*p, pid_probes(*p)?)),                                             // single L: load probe set
  many => { let mut ms = String::from("several L processes; give a PID:");      // multiple L: list cmdlines
   for &p in many { let mut rw = fs::read(format!("/proc/{p}/cmdline"))         // NUL-separated argv bytes
     .unwrap_or_default(); for b in &mut rw { if *b == 0 { *b = b' '; } }       // replace NULs with spaces
    let _ = write!(ms, "\n  {p}  {}", String::from_utf8_lossy(&rw).trim()); }   // indented PID + cmdline
   Err(ms) } } }                                                                // fail without attaching
fn on_path(bin: &str) -> Option<PathBuf> {                                      // locate executable on PATH
 std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(bin)).find(   // search each PATH entry
  |p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)) }    // executable regular file
fn chk_cache(dr: &Path, ap: &Path) -> Res { for (p, d) in [(Path::new(CACHE),   // verify cache perms + gate
 true), (dr, true), (ap, false)] { let m = er(if d { fs::symlink_metadata(p)    // reject symlinks on dirs
 } else { fs::metadata(p) }, &format!("unsafe cache {}", p.display()))?;        // stat error fails closed
 if (d && !m.file_type().is_dir()) || m.uid() != 0 || m.mode() & 0o022 != 0 {   // require root + !g/o+w
  return Err(format!(concat!("unsafe cache {} (must be root-owned, ",           // reject writable cache path
   "not group/other writable)"), p.display())); } } gate(ap, true) }            // verify runner >= 0.23.3
fn find_bt() -> Res<(PathBuf, bool)> {                                          // resolve (tracer, needs_unsh)
 if let Some(v) = std::env::var_os("LTRACE_BPFTRACE") {                         // 1. env override, no fallback
  if v.is_empty() { return Err("LTRACE_BPFTRACE is empty".into()); }            // empty override fails closed
  let p = PathBuf::from(v); gate(&p, false)?; return Ok((p, false)); }          // override must pass gate
 let dr = Path::new(CACHE).join(pin("sha256")); let ap = dr.join(AP);           // 2. extracted pinned cache
 if ap.exists() { chk_cache(&dr, &ap)?; return Ok((ap, true)); }                // cache present: no fallback
 let p = on_path("bpftrace").ok_or("no bpftrace: run  sudo ./ltrace setup")?;   // 3. distro bpftrace on PATH
 gate(&p, false)?; Ok((p, false)) }                                             // distro tracer must pass gate
fn setup(file: Option<&str>) -> Res { if std::env::consts::ARCH != "x86_64" {   // Linux arm64 L has L_PROBES 0
  return Err(concat!("setup is x86-64 only; ",                                  // x86-64 AppImage only
   "install bpftrace 0.23.3+ from your distro").into()); }                      // arch guard
 let (sha, ver, url) = (pin("sha256"), pin("version"), pin("url"));             // fields from BPFTRACE pin
 let dst = Path::new(CACHE).join(sha); let ap = dst.join(AP);                   // final cache dir + AppRun
 let rdy = || println!("ltrace: bpftrace {ver} ready at {}", dst.display());    // setup success banner
 if ap.exists() { chk_cache(&dst, &ap)?; rdy(); return Ok(()); }                // idempotent offline re-run
 er(fs::create_dir_all(CACHE), CACHE)?; chm(Path::new(CACHE), 0o755)?;          // ensure 0755 /var/cache/ltrace
 let stg = Path::new(CACHE).join(format!(".{sha}.{}", process::id()));          // atomic per-pid stage dir
 let _ = fs::remove_dir_all(&stg); er(fs::create_dir(&stg), "stage")?;          // create clean staging dir
 let res = (|| -> Res { chm(&stg, 0o755)?; let img = stg.join("bt.AppImage");   // auto-clean stage on failure
  if let Some(src) = file { er(fs::copy(src, &img), src)?; } else {             // offline setup FILE copy
   let (b, a) = on_path("curl").map(|p| (p, &["-fsSL", "-o"][..]))              // prefer curl on PATH
    .or_else(|| on_path("wget").map(|p| (p, &["-qO"][..])))                     // fallback to wget on PATH
    .ok_or("setup needs curl or wget")?;                                        // neither downloader found
   if !ok(Command::new(b).args(a).arg(&img).arg(url))                           // fail-fast silent download
    { return Err(format!("download failed: {url}")); } }                        // download failed
  let so = er(Command::new("sha256sum").arg(&img).output(), "sha256sum")?;      // verify digest before chmod
  if !so.status.success() || String::from_utf8_lossy(&so.stdout)                // check rc 0 and hex digest
   .split_whitespace().next() != Some(sha) { return Err(                        // exact pin sha256 required
   "checksum mismatch; nothing installed".into()); } chm(&img, 0o755)?;         // abort or mark executable
  if !ok(Command::new(&img).arg("--appimage-extract").current_dir(&stg)         // extract squashfs once
   .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()))           // silence squashfs output
   { return Err("extract failed; nothing installed".into()); }                  // extraction failed
  let _ = fs::remove_file(&img); gate(&stg.join(AP), true)?;                    // drop 195 MB img + gate
  if let Err(e) = fs::rename(&stg, &dst) && !ap.exists()                        // publish atomically or race
   { return Err(format!("install {}: {e}", dst.display())); } rdy(); Ok(())     // report ready on stdout
 })(); let _ = fs::remove_dir_all(&stg);                                        // clean failed or raced stage
 if res.is_err() { let _ = fs::remove_dir(CACHE); } res }                       // drop empty cache on error
fn parse_args(a: &[&str]) -> Res<Cmd> { let pos = |s: &str, w| s.parse().ok()   // pure CLI grammar parser
  .filter(|&n| n > 0).ok_or_else(|| format!("invalid {w} '{s}'"));              // positive u32 (> 0) helper
 match a { [] | ["-h" | "--help"] => return Ok(Cmd::Help),                      // help needs no root
  ["-V" | "--version"] => return Ok(Cmd::Ver), ["setup", rs @ ..] => return     // version or setup subcmd
  match rs { [] => Ok(Cmd::Setup(None)), [f] => Ok(Cmd::Setup(Some((*f).into()) // online or offline setup
  )), [x, ..] => Err(format!("unexpected argument '{x}'")) }, _ => {} }         // extra arg after setup
 let (pd, rt) = match a.first() {                                               // optional leading numeric PID
  Some(tk) if !tk.is_empty() && tk.bytes().all(|b| b.is_ascii_digit()) =>       // all-digits token is PID
   (Some(pos(tk, "PID")?), &a[1..]), _ => (None, a) };                          // consume PID or auto-find
 match rt { ["list"] => Ok(Cmd::List(pd, false)), ["list", "all"] =>            // public or all probes
  Ok(Cmd::List(pd, true)), ["list", "all", x, ..] | ["list", x, ..] |           // bad modifier or extra arg
  [_, _, x, ..] => Err(format!("unexpected argument '{x}'")),                   // reject trailing tokens
  [nm] => Ok(Cmd::Run(pd, (*nm).into(), None)),                                 // untimed recipe or FILE.bt
  [nm, sc] => Ok(Cmd::Run(pd, (*nm).into(), Some(pos(sc, "seconds")?))),        // time-boxed run
  [] => Err("missing recipe or command after PID".into()) } }                   // bare PID is incomplete
fn run(av: &[&str]) -> Res { match parse_args(av)? {                            // parse before root check
 Cmd::Help => { help(&mut std::io::stdout()); Ok(()) }                          // help needs no root
 Cmd::Ver => { println!("ltrace {} (bpftrace {})", env!("CARGO_PKG_VERSION"),   // version + pin on one line
  pin("version")); Ok(()) }                                                     // exit 0 without root
 _ if !is_root() => Err(format!("needs root: sudo ./ltrace {}", av.join(" "))), // single root check (DESIGN)
 Cmd::Setup(f) => setup(f.as_deref()),                                          // fetch, verify, extract
 Cmd::List(pd, all) => { let (p, ps) = pick_l(pd)?; for n in ps {               // list needs no bpftrace
  if all || is_pub(&n) { println!("usdt:/proc/{p}/exe:l:{n}"); } } Ok(()) }     // emit sorted usdt specs
 Cmd::Run(pd, nm, sec) => { let mut a = Vec::new();                             // bind L_BIN and exec tracer
  let bd = REC.iter().find(|&&(n, p, _, _)| n == nm || p == format!(            // built-in name or file stem
   "recipes/{nm}.bt")).map_or_else(|| if Path::new(&nm).exists() {              // custom .bt file on disk
    er(fs::read_to_string(&nm), &nm) } else { help(&mut std::io::stderr());     // unknown: show help on err
    Err(format!("unknown recipe or file '{nm}'")) }, |r| Ok(r.3.into()))?;      // embedded recipe text
  let ((bt, un), (p, _)) = (find_bt()?, pick_l(pd)?); let ps = p.to_string();   // gate tracer, then locate L
  let pg = bd.replace("L_BIN", &format!("/proc/{p}/exe"));                      // bind deleted memfd exe
  let dr = sec.map_or_else(String::new, |s| format!(" for {s}s"));              // optional time-box suffix
  eprintln!("ltrace: {nm} on L {p}{dr}; Ctrl-C stops and prints");              // run banner on stderr
  if let Some(s) = sec { a.extend(["timeout", "--preserve-status", "-s", "INT", // external SIGINT timeout box
   &s.to_string()].map(Into::into)); }                                          // duration in seconds
  if un { a.extend(["unshare", "--mount", "--propagation", "private"]           // private mount namespace
   .map(Into::into)); } a.push(bt.into_os_string());                            // wraps cached AppRun only
  a.extend(["-e", &pg, "-p", &ps].map(Into::into));                             // inline script + target PID
  let (hd, tl) = a.split_first().expect("argv");                                // program + remaining args
  let e = Command::new(hd).args(tl).env("APPIMAGE_EXTRACT_AND_RUN","1").exec(); // replace current process
  Err(format!("cannot run {}: {e}", Path::new(hd).display())) } } }             // exec only returns on error
fn main() -> ExitCode { let av: Vec<_> = std::env::args().skip(1).collect();    // entry point: single fail
 let rf: Vec<_> = av.iter().map(String::as_str).collect();                      // borrowed slice for run
 run(&rf).map_or_else(|e| fail(&e), |()| ExitCode::SUCCESS) }                   // route Err through fail

#[cfg(test)] mod tests { use super::*;                                          // pure unit tests (no root)
 #[test] fn cli_parses_commands_and_rejects_bad_pid_seconds_and_extras() {      // DESIGN s8 CLI parse tests
  for (av, ex) in [(&[][..], Cmd::Help), (&["-V"], Cmd::Ver), (&["--version"],  // help, short/long version
   Cmd::Ver), (&["setup"], Cmd::Setup(None)), (&["setup", "/a"], Cmd::Setup(    // online + offline setup
   Some("/a".into()))), (&["list"], Cmd::List(None, false)), (&["42", "list",   // auto + explicit PID list
   "all"], Cmd::List(Some(42), true)), (&["42", "evals", "10"], Cmd::Run(       // timed recipe with PID
   Some(42), "evals".into(), Some(10)))] { assert_eq!(parse_args(av),Ok(ex)); } // every valid form parses
  for bd in [&["0", "list"][..], &["evals", "0"], &["evals", "5", "x"],         // PID 0, SEC 0, extra arg
   &["setup", "a", "b"], &["42", "list", "foo"], &["42"]]                       // setup/list extra, bare PID
   { assert!(parse_args(bd).is_err(), "{bd:?}"); } }                            // reject every bad form
 #[test] fn version_parser_enforces_minimum_gate_and_rejects_garbage() {        // DESIGN s8 parse_ver tests
  assert!(parse_ver("bpftrace 0.20.2").unwrap() < MIN                           // 0.20.2 fails gate
   && ["v0.23.3", "bpftrace v0.27.1-dirty", "0.23.5-1ubuntu1", "0.24"]          // valid >= 0.23.3 inputs
    .into_iter().all(|s| parse_ver(s).unwrap() >= MIN));                        // each passes gate
  assert!(["", "garbage", "v1", "1.x", "v.2.3", "1.2.3.4"].into_iter()          // malformed versions
   .all(|s| parse_ver(s).is_none())); }                                         // each yields None
 #[test] fn note_walker_keeps_only_complete_l_provider_probes() {               // DESIGN s8 note walker test
  let (mut b, mut gt) = (Vec::new(), BTreeSet::new());                          // hand-built SHT_NOTE blob
  let mut add = |pv: &[u8], pr: &[u8]| { let mut d = vec![0; 24];               // append one stapsdt note
   for s in [pv, pr] { d.extend(s); d.push(0); } let n = d.len().try_into();    // provider + probe C strings
   for x in [8u32, n.unwrap(), 3] { b.extend(x.to_le_bytes()); }                // namesz=8, descsz, type=3
   b.extend(b"stapsdt\0"); b.extend(&d); b.resize((b.len() + 3) & !3, 0); };    // 8B name + 4-aligned desc
  add(b"ll", b"x"); add(b"l", b"error"); add(b"l", b"eval__start");             // foreign + two valid l notes
  b.extend([8,0,0,0,40,0,0,0,3,0,0,0,b's',b't']); walk_notes(&b, &mut gt);      // truncated note + walk
  assert_eq!(gt, ["error", "eval__start"].map(str::to_owned).into()); }         // foreign + truncated dropped
 #[test] fn family_filter_accepts_all_seventeen_public_probes_only() {          // DESIGN s8 FAM check
  let mut p = concat!("eval__start eval__done function__entry ",                // eval + function
   "function__return load__start load__done read__start read__done ",           // function + load + read
   "decode__start decode__done task__start task__done lock__wait__start ",      // decode + task + lock
   "lock__wait__done heap__grow error mark").split(' ');                        // lock + heap + error + mark
  assert!(p.clone().count()==17 && p.all(is_pub) && !is_pub("wt_rng_slice")); } // all 17 only, hide internal
 #[test] fn recipe_table_is_unique_has_l_bin_and_fits_fifty_chars() {           // DESIGN s8 table invariants
  let mut ns = BTreeSet::new(); assert!(pin("sha256").len() == 64               // unique set + hex sha256 pin
   && pin("version").starts_with('v') && pin("url").starts_with("https://"));   // verify version + url pin keys
  for &(n, p, d, bd) in REC { assert!(ns.insert(n) && bd.contains("L_BIN")      // unique name + L_BIN token
   && d.len() <= 50 && p.strip_prefix("recipes/")                               // <= 50 desc + recipes/
    .and_then(|s| s.strip_suffix(".bt")).is_some(), "{n}"); } } }               // valid recipes/*.bt path
