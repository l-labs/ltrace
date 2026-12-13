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
 #[test] fn family_filter_accepts_nineteen_public_probes_and_gates_abi() {      // FAM public filter + abi
  let p: BTreeSet<String> = concat!("eval__start eval__done function__entry ",  // eval + function
   "function__return load__start load__done read__start read__done ",           // function + load + read
   "decode__start decode__done task__start task__done lock__wait__start ",      // decode + task + lock
   "lock__wait__done heap__grow error mark bang__start bang__done").split(' ')  // lock, heap, error, mark,
   .map(str::to_owned).collect(); assert!(p.len() == 19 && abi(&p).is_ok()      // bang: all 19, the new set
   && p.iter().all(|s| is_pub(s)) && !is_pub("wt_rng_slice")                    // passes the gate, internal
   && abi(&[].into()) == Err(NEED.into())); }                                   // hidden, an old L refused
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
  for &(n, _, _, bd) in REC { let b = bd.replace("L_SCHED\n", SCHED)            // each recipe as it runs
   .replace("L_WALK\n", WALK); assert!(!b.contains("ustack") && !b              // no user native stack (a
   .split('%').skip(1).any(|t| t.trim_start_matches(|c: char| c == '-'          // packed L: raw addresses);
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
