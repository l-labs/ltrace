//! ltrace's unit tests: pure, no root, no L (main.rs includes this file).
use super::*; use Cmd::*;                                                       // the parent module, its CLI
 #[test] fn cli_parses_commands_and_rejects_bad_pid_seconds_and_extras() {      // every CLI form
  for (av, ex) in [(&[][..], Help(None)), (&["-h"], Help(None)),                // usage spellings,
   (&["help", "evals"], Help(Some("evals".into()))), (&["--version"], Ver),     // recipe help, version
   (&["setup"], Setup(false, None)), (&["--setup", "--check"], Setup(true,      // setup, check only
   None)), (&["setup", "/a"], Setup(false, Some("/a".into()))), (&["list"],     // offline FILE,
   List(None, false)), (&["42", "list", "all"], List(Some(42), true)),          // auto + PID list
   (&["42", "evals", "10"], Run(Some(42), "evals".into(), Some(10))),           // timed run with PID,
   (&["svg"], Flame(true, None)),                                               // flame from stdin
   (&["fold", "a"], Flame(false, Some("a".into())))]                            // or a FILE
   { assert_eq!(parse_args(av), Ok(ex)); }                                      // each valid form
  for bd in [&["0", "list"][..], &["evals", "0"], &["evals", "5", "x"],         // PID 0, SEC 0, extra arg
   &["setup", "a", "b"], &["setup", "--check", "/a"], &["setup", "--x"],        // bad setup forms
   &["help", "a", "b"], &["-h", "x"], &["42", "list", "x"], &["42"],            // bad help/list, bare PID,
   &["svg", "a", "b"]]                                                          // two flame FILEs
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
 #[test] fn recipe_help_prints_the_header_tags_and_a_run_line() {               // help_rec reads the header
  let mut o = vec![]; assert!(help_rec("evals", &mut o).is_ok());               // a known recipe prints
  let t = String::from_utf8_lossy(&o); let l: Vec<_> = t.lines().collect();     // five lines: name (file),
  assert!(l.len() == 5 && l[0] == "evals (recipes/eval_latency.bt)" && [        // then asks, read, cost
   "asks: Which", "read: ", "cost: ", "run:  sudo ./ltrace evals 10"].iter()    // from its .bt header and
   .zip(&l[1..]).all(|(p, l)| l.starts_with(p) && l.len() <= 80));              // a run line, in 80 cols
  assert!(help_rec("nope", &mut o).unwrap_err().contains("cpu, off")); }        // unknown lists names
 #[test] fn note_walker_keeps_only_complete_l_provider_probes() {               // ELF SHT_NOTE walker
  let (mut b, mut gt) = (Vec::new(), BTreeSet::new());                          // hand-built SHT_NOTE blob
  let mut add = |pv: &[u8], pr: &[u8]| { let mut d = vec![0; 24];               // append one stapsdt note
   for s in [pv, pr] { d.extend(s); d.push(0); } let n = d.len().try_into();    // provider + probe C strings
   for x in [8u32, n.unwrap(), 3] { b.extend(x.to_le_bytes()); }                // namesz=8, descsz, type=3
   b.extend(b"stapsdt\0"); b.extend(&d); b.resize((b.len() + 3) & !3, 0); };    // 8B name + 4-aligned desc
  add(b"ll", b"x"); add(b"l", b"error"); add(b"l", b"eval__start");             // foreign + two valid l notes
  b.extend([8,0,0,0,40,0,0,0,3,0,0,0,b's',b't']); walk_notes(&b, &mut gt);      // truncated note + walk
  assert_eq!(gt, ["error", "eval__start"].map(str::to_owned).into()); }         // foreign + truncated dropped
 #[test] fn family_filter_accepts_21_public_probes_and_gates_format() {         // FAM filter + format gate
  let p = ps21(); let g = |s: &P| lack(":l:bang__start", s);                    // the format gate run uses:
  let v2: P = ["eval__start", "bang__start_v2"].map(str::to_owned).into();      // exact, so a _v2 is refused
  assert!(p.len() == 21 && g(&p).is_none() && p.iter().all(|s| is_pub(s))       // new set passes the gate,
   && !is_pub("wt_rng_slice") && g(&v2).is_some()                               // internal hidden, a _v2 and
   && g(&[].into()).as_deref() == Some("bang__start")); }                       // an old L out, as in 0.3.1
 fn ps21() -> P { concat!("eval__start eval__done function__entry ",            // the 21 public probes
  "function__return load__start load__done read__start read__done ",            // function + load + read
  "decode__start decode__done task__start task__done lock__wait__start ",       // decode + task + lock
  "lock__wait__done heap__grow error mark bang__start bang__done ",             // lock, heap, error, mark,
  "conn__open conn__close").split(' ').map(str::to_owned).collect() }           // bang, conn
 #[test] fn lack_names_exact_globs_and_skips_comments_and_strings() {           // lack, cases 1a-1c
  let p = ps21(); let n = |g: &str| lack(g, &p);                                // on the 21-probe set:
  let x: P = ["eval__start", "conn__open_v2"].map(str::to_owned).into();        // exact names: no prefix and
  assert!(lack("u:l:eval__sta {", &x).as_deref() == Some("eval__sta")           // no longer name stands in
   && lack("u:l:conn__open {", &x).as_deref() == Some("conn__open"));           // for the one asked for
  assert!(n("// u:l:no\n/* u:l:no */ BEGIN { printf(\"u:l:x \\\" u:l:y\"); }")  // names in comments and in
   .is_none() && n("/*/ u:l:no */ u:l:yes {").as_deref() == Some("yes")         // strings (escapes too) skip;
   && n("// c\nu:l:nope {").as_deref() == Some("nope"));                        // code after a comment counts
  assert!(n("u:l:*missing").as_deref() == Some("*missing") && n(                // a glob must match a probe:
   "u:l:eval__*missing").as_deref() == Some("eval__*missing") && n(             // *missing, eval__*missing
   "u:l:eval__* u:l:* u:l:*__done u:l:conn__*e").is_none());                    // fail; real globs pass;
  let w = format!("u:l:{}missing", "*".repeat(40));                             // bpftrace's matcher: no
  let t = std::time::Instant::now(); assert!(n(&w).is_some()                    // backtracking (eval__*t
   && n("u:l:eval__*t").as_deref() == Some("eval__*t")                          // misses eval__start), and
   && t.elapsed().as_millis() < 100); }                                         // linear in the pattern
 #[test] fn a_block_pastes_only_where_its_probes_are_and_a_recipe_refuses() {   // inc + lack: L_CONN?
  let all: P = ["eval__start", "eval__done", "conn__open", "conn__close"]       // an L with the conn probes
   .map(str::to_owned).into(); let old: P =                                     // and one without them
   all.iter().filter(|s| !s.starts_with("conn")).cloned().collect();            // (0.3.1's L)
  let (cl, cn) = (rec("clients").unwrap().3, rec("conns").unwrap().3);          // clients pastes conn.inc
  let (nw, od) = (inc(cl, &all), inc(cl, &old)); assert!(cl.contains("L_CONN")  // on the new L, nothing on
   && nw.contains("l:conn__close") && !od.contains("l:conn__")                  // the old: no token left
   && !nw.contains("L_CONN?\n") && !od.contains("L_CONN?\n"));                  // either way
  assert!(lack(cn, &all).is_none() && lack(cn, &old).as_deref()                 // conns: refused on the old
   == Some("conn__open") && lack(&inc(cl, &old), &old).is_none()); }            // L, naming its probe
 #[test] fn a_mandatory_block_is_pasted_and_refuses_without_its_probe() {       // case 2: tsa, off need
  let p: P = ps21().into_iter().filter(|s| s != "lock__wait__done").collect();  // sched.inc: on an L without
  for r in ["tsa", "off"] { let b = inc(rec(r).unwrap().3, &p);                 // lock__wait__done the block
   assert!(b.contains("lock__wait__done") && lack(&b, &p).as_deref()            // stays (no half program) and
    == Some("lock__wait__done"), "{r}"); } }                                    // the run refuses, naming it
 #[test] fn recipe_table_is_unique_with_headers_and_fits_sixty_chars() {        // REC + pin invariants
  let mut ns = BTreeSet::new(); assert!(pin("sha256").len() == 64               // unique set + hex sha256 pin
   && pin("version").starts_with('v') && pin("url").starts_with("https://"));   // version + url pin keys
  for &(n, _, d, bd) in REC { assert!(ns.insert(n) && d.len() <= 60 && bd       // unique names; desc fits
   .lines().zip(["// ASKS: ", "// READ: ", "// COST: "]).all(|(l, t)| l         // help; the three tags open
   .starts_with(t) && l.len() > t.len() && l.len() <= 72), "{n}"); }            // the .bt, set, <= 72 cols
  let (mut o, mut hs) = (vec![], vec![]); help_all(&mut o);                     // help: every line in 80
  for l in String::from_utf8_lossy(&o).lines() { assert!(l.len() <= 80, "{l}"); // cols; each GRP heading
   hs.extend(GRP.iter().filter(|g| l == format!(" {}", g.1)).map(|g| g.0)); }   // printed once, above the
  assert!(rec("workload").is_some() && hs == ["top", "errors", "tsa"]); }       // row it names; stem alias
 #[test] fn recipes_print_64_bits_and_samplers_skip_usdt_and_native_stacks() {  // the publish lints, in code:
  let ps = ps21();                                                              // every block pasted
  for &(n, _, _, bd) in REC { let b = inc(bd, &ps);                             // each recipe as it runs
   assert!(!b.lines().any(|l| l.trim().starts_with("L_")), "{n}");              // (no block token is left)
   assert!(!b.contains("ustack") && !b                                          // no user native stack (a
   .split('%').skip(1).any(|t| t.trim_start_matches(|c: char| c == '-'          // no symbols: raw addresses);
   || c.is_ascii_digit()).starts_with(['d', 'i', 'u'])), "{n}");                // no 32-bit %d/%i/%u
   assert!(!smp(&b) || !b.contains("usdt:") && b.contains("L_PID"), "{n}"); }   // a sampler: no -p, no USDT
  assert!(["cpu", "faults"].iter().all(|n| smp(rec(n).unwrap().3))              // (it would arm every L of
   && !smp(rec("tsa").unwrap().3)); }                                           // that file), its own pid
 #[test] fn fold_merges_reverses_and_cleans_and_svg_closes_and_escapes() {      // flame: the section grammar
  let t = concat!("run\n== folded ns total 9: t <x>\n\x1e3 main;lock;sym\n",    // RS row: weight, roots,
   "  k_leaf+1\n  k_root+2\n\x1fin;ner\x1fout\nmore\n\x1e2 main;lock;sym\n",    // kernel leaf first, then
   "  k_leaf+9\n  k_root\n\x1fin;ner\x1fout\nmore\n== end\nafter\n");           // US q frames, innermost
  let s = flame::fold(t).unwrap(); assert_eq!((s.u.as_str(), s.n), ("ns", 9));  // first; offsets dropped
  assert_eq!(s.rw.iter().collect::<Vec<_>>(), [(&["main", "lock", "sym",        // so the rows merge: one
   "out more", "in ner", "k_root", "k_leaf"].map(String::from).to_vec(), &5)]); // path, root first
  for b in [&t[..t.len() - 13], &t.replace("9\n", "9\n== folded x")] {          // no "== end", or two
   assert!(flame::fold(b).is_err()); } let g = flame::svg(&s);                  // sections: refused
  assert!(g.matches("<g>").count() == 8 && g.matches("</g>").count() == 8       // 7 frames + all, closed;
   && g.contains("t &lt;x&gt;") && g.contains("width=\"1180.0\"")               // title escaped; root full
   && g.contains("44% of the total is not drawn")); }                           // width; 4 of 9 lost: said
 #[test] fn svg_children_tile_their_parent_and_a_whole_section_says_nothing() { // a: 3 b + 1 c; d: 4 of 8
  let s = flame::fold(concat!("== folded samples total 8: t\n\x1e3 a;b\n",      // samples: no unit scaling
   "\x1e1 a;c\n\x1e4 d\n== end\n")).unwrap(); let g = flame::svg(&s);           // 0.1 px units, 1475 each:
  assert!(["\"1180.0\"", "\"442.5\"", "\"147.5\""].iter().all(|w| g.matches(w)  // the root; b and c sum to
   .count() == 1) && g.matches("width=\"590.0\"").count() == 2                  // a's 590.0, which d
   && g.contains("x=\"452.5\" y") && !g.contains("not drawn")); }               // matches; c starts where b
