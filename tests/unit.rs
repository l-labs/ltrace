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
   (&["fold", "a"], Flame(false, Some("a".into()))),                            // or a FILE
   (&["support"], Sup(None, None, true)), (&["42", "support", "9", "nocpu"],    // support: PID, SEC,
   Sup(Some(42), Some(9), false)), (&["support", "/hdb"], Dir("/hdb".into()))]  // no sampler; a folder
   { assert_eq!(parse_args(av), Ok(ex)); }                                      // each valid form
  for bd in [&["0", "list"][..], &["evals", "0"], &["evals", "5", "x"],         // PID 0, SEC 0, extra arg
   &["setup", "a", "b"], &["setup", "--check", "/a"], &["setup", "--x"],        // bad setup forms
   &["help", "a", "b"], &["-h", "x"], &["42", "list", "x"], &["42"],            // bad help/list, bare PID,
   &["svg", "a", "b"], &["42", "support", "/hdb"], &["support", "9", "x"]]      // two flame FILEs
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
 #[test] fn note_walker_keeps_whole_probes_and_list_names_them() {              // ELF SHT_NOTE walker
  let (mut b, mut gt) = (Vec::new(), BTreeSet::new());                          // hand-built SHT_NOTE blob
  let mut add = |pv: &[u8], pr: &[u8]| { let mut d = vec![0; 24];               // append one stapsdt note
   for s in [pv, pr] { d.extend(s); d.push(0); } let n = d.len().try_into();    // provider + probe C strings
   for x in [8u32, n.unwrap(), 3] { b.extend(x.to_le_bytes()); }                // namesz=8, descsz, type=3
   b.extend(b"stapsdt\0"); b.extend(&d); b.resize((b.len() + 3) & !3, 0); };    // 8B name + 4-aligned desc
  add(b"ll", b"x"); add(b"l", b"error"); add(b"l", b"eval__start");             // foreign + two valid l notes
  b.extend([8,0,0,0,40,0,0,0,3,0,0,0,b's',b't']); walk_notes(&b, &mut gt);      // truncated note + walk
  assert_eq!(gt, ["l:error", "l:eval__start", "ll:x"].map(str::to_owned)        // truncated dropped; the provider
   .into()); let p = ["l:error", "l:wt_rng", "libc:setjmp", "lpq:open"].map(    // kept: list names
   str::to_owned).into(); assert_eq!(specs("/a.so", &p, false), ["usdt:/a.so:"  // a plugin's own probes
   .to_owned() + "l:error", "usdt:/a.so:lpq:open".into()]);                     // beside L's public ones, never
  assert_eq!(specs("/a.so", &p, true).len(), 3); }                              // libc's; all adds L's internal ones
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
   assert_eq!(bd.contains("L_WALK"), bd.contains("BEGIN { @fz = \"\";"));       // who walks sets the empty string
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
#[test] fn support_shows_a_text_as_a_length_and_a_counted_number() {            // the rule of mask.rs
 let mut m = mask::Mask::default(); assert_eq!((m.text("abc"), m.text("abc"),   // the same text, the same number,
  m.text("de"), m.text("")), ("***3#1".into(), "***3#1".into(),                 // counted in this file;
 "***2#2".into(), "".into())); assert_eq!(m.path("/hdb/px"), "/***3#3/***2#4"); // a path name by name
 assert_eq!(m.head(&"\u{e9}".repeat(99), 127), "***64#5");                      // L cuts by bytes
 for (e, w) in [("type", "type"), ("/a/b: No such file", "***18#6"),            // L's own errors by their word,
  ("joe", "***3#7"), ("type: joe", "type: ***3#7"), ("", "")] {                 // any other as a text
  assert_eq!(m.error(e), w, "{e}"); } assert_eq!(m.stack(                       // functions by name,
  "(top level);.a.pay;{x+joe};joe pw"), "(top level);.a.pay;***7#8;***6#9");    // no text of one
 for (l, w) in [(".a.pay 12 us, 0x1f\n", ".a.pay 12 us, 0x1f\n"), ("zebra 7\n", // the gate: words of the list
  "*** 7\n"), ("a=zebra kernel", "*** kernel"), ("***3#7", "***3#7")] {         // and numbers only
  assert_eq!(m.line(l), w); } }                                                 // blanks stay
#[test] fn support_names_a_column_by_its_header() {                             // the headers L writes: 3 floats plain,
 let c = |t: u8, f: u8, n: u16| { let mut h = [0u8; 32]; h[4] = t; h[7] = f;    // 1,000 longs compressed
  h[8..10].copy_from_slice(&n.to_le_bytes()); card::mark(&h, 64) };             // in a file of 64 bytes
 assert_eq!(c(9, 0, 3), "L column, float, 3 values");                           //
 assert_eq!(c(7, 0x9a, 1000), "L column, long, 1000 values");                   // its flags stand in byte 7
 assert_eq!(c(7, 0, 4097), "another kind"); }                                   // more rows than the file can hold
#[test] fn support_holds_no_password_wherever_it_stood() {                      // one word in every place, then the whole
 let me = std::process::id(); for (i, pw) in ["ZQXJVKWY", "ZQX@JV:KW",          // file is searched. Letters, signs of a
  "91827364551", "+-!?%&~", "ZQX JVK'W",                                        // link, digits, signs alone, blanks,
  "\u{e9}\u{e0}\u{e7}\u{f8}\u{f1}\u{fc}",                                       // letters beyond ASCII,
  "\u{1d54f}\u{1d518}\u{1d519}\u{1d54e}\u{1d550}\u{1d517}"].iter()              // and beyond 16 bits
  .enumerate() { let mut m = mask::Mask::default(); let d = std::env            // letters of 2 and of 4 bytes
  ::temp_dir().join(format!("ltrace-p{me}-{i}")); let at = |n: &str| d.join(n)  // a folder with that name in it
  .display().to_string(); let _ = fs::remove_dir_all(&d); fs::create_dir_all(d  // for a folder,
  .join(pw)).unwrap(); let c = |t: String| support::rec1(format!("\x1e{t}")     // a file, a link
  .replace('|', "\x1f").as_bytes()).unwrap(); let ask = [pw.to_string(),        // the texts a user can write:
  format!("hopen`:db1:5010:joe:{pw}"), format!("{{[u;p]p~\"{pw}\"}}"), format!( // q, a check of logins,
  "s)ALTER USER joe PASSWORD '{pw}'"), format!("p)login(pw='{pw}')"), format!(  // SQL, Python,
  "https://joe:{pw}@db1/x?key={pw}"), format!("`{pw}`b!(1;{pw})")];             // a link, names and numbers
  let mut r = vec![]; let mut u = vec![]; for q in &ask { let f = format!(      // each in every text field of
   "pay;{{{}}}", q.replace(';', " ")); for t in [format!(                       // each record (L has no ; in a frame)
   "Q|{q}|{q}|0|5|5000000|2000000"), format!("Q|{q}||3|5|5000000|2000000"),     // evals
   format!("F|09:30:01|7000|0|5|{q}|{q}|0|1500"), format!(                      // slow ones, cut
   "F|09:30:01|7000|4|5|{q}|{q}|2000|1500"), format!("X|09:30:02|{q}|{f}|{q}"), // and whole; errors
   format!("X|09:30:02|type: {q}|{f}|{q}"), format!("R|{q}|{f}|{q}|3"),         // with L's word too
   format!("G|{f}|1|2|8192|4096"), format!(                                     // memory
   "D|sym:dict:2b|32773889|{f}|{q}|2|1000|9000"), format!(                      // decodes
   "I|0|:/hdb/{q}|1|1|5000|5000"), format!("L|sym|{f}|1|1|2000|2000"),          // files, locks
   format!("O|09:30:00|{q}|5|0|0|{q}"), format!("C|09:30:09|{q}|5|0|2|9000")] { // links
   r.push(c(t)); } let g = f.replace("pay;", ""); u.push(c(format!(             // CPU samples
   "U|0|{g}|{q}|{g}|{q}|{g}|{g}|f|4096|do_x+1|7"))); }                          // in all frames, in braces and bare
  let mut v = support::body(&r, &u, &mut m, 1000); let mut put = |n: S, s:      // the parts of the tracers, then
   Res<String>| v.push((n, "", s, "")); let raw = [&[255, 1, 0, 0, 0, 0, 0, 0,  // the others. A log:
   0, 0, 3, 0, 0, 0, 245][..], pw.as_bytes(), &[0, 245], pw.as_bytes(), &[0,    // symbols and
   10, 0, pw.len() as u8, 0, 0, 0], pw.as_bytes()].concat(); fs::write(at(      // a string
   &format!("{pw}/{pw}.log")), raw).unwrap();                                   // in it
   fs::write(at("7.crash.l"),                                                   // a crash file with it in all
format!("(`crash;1;11;0)\n(`bid;\"0a1b\")\n(`f;{q};{q})\n(`a;{q};7;0;3)\n{pw}", // that isn't L's own number:
    q = format!("\"{pw}\""))).unwrap();                                         // names, texts, a torn line;
   fs::write(at("out"), format!("{pw}\n'{pw}\n'type: {pw}\nu| {pw}\n"))         // and what L printed
  .unwrap(); #[cfg(unix)] std::os::unix::fs::symlink(at(pw), at("l")).unwrap(); // a link to it
  let dir = d.display().to_string(); let log = at(&format!("{pw}/{pw}.log"));   // the paths
  let ss = |a: &str, i: u32, o: u32, p: &str| format!(concat!("u_str ESTAB 0 ", // what ss prints of a Unix link:
   "0 /t/{} {} * {} users:((\"x\",pid={},fd=3))\n"), a, i, o, p);               // a path, its inode, the other end
  let (a, b) = (format!("a {pw} b"), format!("{pw} {pw}")); let u = [ss(&a, 7,  // paths with one blank or more, the
   8, &me.to_string()), ss(&b, 8, 7, "1"), ss(pw, 9, 10, &me.to_string()),      // password at each place in them;
   ss(pw, 10, 9, pw)].concat();                                                 // and in place of a process number
  put("links", card::links(&u, me, &mut m));                                    // the table of the links;
  put("log", card::log(&log, &mut m, 1 << 20).ok_or("no".into()));              // each reader
  put("crash",                                                                  // that takes a folder
   card::crash(&dir, &mut m)); put("output", card::output(vec![(at(pw), er(     // of card.rs
   File::open(at("out")), ""))], &mut m)); put("folder", card::folder(&dir,     // that takes a file
   &mut m)); put("named", Ok(card::named(me, &[log.clone(), at(pw), pw          // there and not there
   .to_string()], &mut m))); #[cfg(target_os = "linux")] { let mut k =          // and a process whose
   Command::new("sh").args(["-c", "sleep 60; :", pw, &log]).env("LHOME", pw)    // arguments, settings,
   .env("L_PYTHON", at(pw)).env("ZQXJVKWY", pw).current_dir(at(pw)).stdin(File  // directory, input
   ::open(&log).unwrap()).stdout(File::create(at(&format!("{pw}/o"))).unwrap()) // and output
   .spawn().unwrap(); let p = k.id(); put("process", card::process(p,           // have it in their name
    "/bin/sh", 21, &mut m)); put("threads", card::threads(p, 0, &mut m));       // where it stands,
  put("files", card::files(p, &mut m)); put("sockets", card::socks(p, &mut m)); // its files, its links,
   put("largest", card::big(p, &mut m)); put("logs", card::logs(                // the machine,
    &card::open_logs(p), &mut m)); put("kernel", card::kernel(p, &mut m));      // the kernel's lines
   put("host", card::host(&mut m)); let _ = k.kill(); let _ = k.wait(); }       // our own child
  let (f, n) = support::save(&format!("ut-pw{me}-{i}")).unwrap();               // the file as a
  let h = format!("about {}\n", m.path(&at(pw)));                               // reader gets it,
  support::write(f, &n, &h, &v, &[], &m).unwrap();                              // with a head
  let o = fs::read_to_string(&n).unwrap(); let _ = fs::remove_file(&n); let _ = // is read back
   fs::remove_dir_all(&d); let ch: Vec<char> = pw.chars().collect();            // and searched
  let bad: Vec<_> = o.lines().filter(|l| ch.windows(5.min(ch.len())).any(|w| l  // for any five
  .contains(&w.iter().collect::<String>()))).collect(); assert!(bad.is_empty(), // letters of it
   "{pw}: {bad:#?}"); assert!(o.contains("in pay;***") && o                     // and the file still
   .contains("\nIt holds")                                                      // says what it is,
   && o.lines().count() > 150, "{o}"); } }                                      // says something
 #[test] fn support_shows_texts_reasons_and_what_was_lost() {                   // records into parts
  use support::{Rec1, body, prog, rec1}; let mut m = mask::Mask::default();     // the tables
  let c = |t: &str| rec1(t.replace('|', "\x1f").as_bytes()); assert!(           // a record as the tracer prints it:
   c("\x1eS|7").is_some() && c("noise\n\x1eP|0|1|2|3|4").is_some());            // also after bpftrace's own lines
  for b in ["", "S|7", "\x1eZZ|7", "\x1eS|7|8", "\x1eS|x", "\x1eM|1"] {         // no mark, unknown tag, a field
   assert!(c(b).is_none(), "{b}"); }                                            // too many, no number
  let r: Vec<Rec1> = ["Q|pay[`joe;99]||0|5|5000000|2000000",                    // one record
   "E|0|5900000|2000000",                                                       // a tag
   "F|09:30:01|7000|0|5|upd|select\nfrom t|2000|1500",                          // a slow call, cut
   "X|09:30:02|type|pay;audit|1+`a", "R|type|pay;audit|1+`a|3",                 // an error
   "G|pay|1|2|8192|4096", "M|1048576|2097152|0",                                // memory
   "D|sym:dict:2b|32773889|pay|select from t|2|1000|9000",                      // a decode: 500 values, type 11, whole, 1
   "I|0|:/hdb/px|1|1|5000|5000", "P|0|1|500|9|9", "L|sym|pay|1|1|2000|2000",    // file, pool, lock
   "A|5|0|3|9000", "O|09:30:00|10.0.0.7|5|0|0|joe",                             // clients, links
   "C|09:30:09|10.0.0.7|5|0|2|9000000", "K|4|0|1|1000|1000", "N|Q|9"]           // the library; a lost row
   .map(|t| c(&format!("\x1e{t}")).unwrap()).into();                            // all of good form
  let u = [c("\x1eU|0|g||||||f|4096|do_x+1|7").unwrap()];                       // a CPU sample
  let b = body(&r, &u, &mut m, 1000); let t: String = b.iter().map(|b| b.2      // the parts, joined
   .clone().unwrap()).collect(); for w in ["***12#1",                           // whole
    "09:30:01  7000 us, on the CPU 1500 us",                                    // its time of day, its CPU time
   "handle 5, 2000 characters\n    ***13#2\n", "query: ***4#3",                 // texts
   "'type in pay;audit", "WHOLE COLUMN", "reason adv_cede",                     // reasons
   "FAILED, or a message of it: read ***1#",                                    // a read or a replay
   "handle 5, sync", "with a user", "other side closed, after 9000 ms",         // links,
    " | kernel: do_x"] {                                                        // CPU,
   assert!(t.contains(w), "{w}\n{t}"); } assert!(!t.contains("f ; g"));         // a bare frame is no name;
    assert!(b[0].3.starts_with("not whole"));                                   // is missing
  let full = [c("\x1eN|Q|4096").unwrap()]; assert!(body(&full, &[], &mut m,     // a full
   9)[0]                                                                        // map says so
   .3.starts_with("4096 different")); let mut p = ps21();                       // a
    p.insert("adv_cede".into());                                                // reason probe
  p.extend(["sdk__call__start", "sdk__call__done"].map(String::from)); let (f,  // all
   no) = prog(&p, true);                                                        // there
  assert!(no.is_empty() && f.contains("l:adv_cede") &&                          // only those
   !f.contains("l:vi_cede"));                                                   // of this L
  p.remove("eval__done"); let (g, no) = prog(&p, false);                        // without one,
   assert!(no.contains(&"BTF")                                                  // its block
   && no.contains(&"eval__start eval__done") && !g.contains("eval__done") &&    // goes
    !g.contains("curtask"));                                                    // nor the sampler's own words
  for x in f.split("\\x1e").skip(1) { let x = x.split("\\x1d").next().unwrap()  // each printf in the program
   .replace("%ld", "7").replace("%s", "?").replace("\\x1f", "|");               // fits its form
   assert!(c(&format!("\x1e{x}")).is_some(), "{x}"); }                          // so none is dropped by mistake
  let q = |a: &[&str]| -> P { a.iter().map(|s| s.to_string()).collect() };      // the gate that support and
  assert!(old(&q(&["eval__start"])).is_err() &&                                 // recipes share:
   old(&q(&["heap__grow"])).is_ok()                                             // the old
   && old(&ps21()).is_ok()); }                                                  // probe format is refused
 #[test] fn support_walks_a_log_and_names_the_place_where_it_breaks() {         // a log of three messages
  let f = std::env::temp_dir().join(format!("ltrace-{}.log",                    // a file of its own
   std::process::id())); let p = f.to_str().unwrap();                           // by its name
  let mut m = mask::Mask::default(); let one = [&[0, 0, 3, 0, 0, 0, 245][..],   // (`upd;`t;1 2)
   b"upd\0", &[245], b"t\0", &[7, 0, 2, 0, 0, 0], &[9; 16]].concat();           // as L writes it
  let mut raw = |b: &[u8]| { fs::write(p, b).unwrap();                          // what it says of a file
   card::log(p, &mut m, 1 << 20).unwrap() };                                    // of these bytes
  for b in [&b""[..], &[255, 1, 0]] { let o = raw(b);                           // empty, or cut in its head:
   assert!(o.contains("too short for the head"), "{o}"); }                      // said, and no crash
  let mut go = |b: &[u8]| raw(&[&[255, 1, 0, 0, 0, 0, 0, 0], b].concat());      // the same behind a head
  let (t, n) = (one.repeat(3), one.len());                                      // three whole messages
  let o = go(&t); assert!(o.contains("whole: 3 messages") &&                    // counted, and shown
   o.contains("(`***3#1;`***1#2;2 x long)"), "{o}");                            // without a name or a value
  let o = go(&t[..3 * n - 5]);                                                  // the third one is torn
  assert!(o.contains(&format!("BREAKS at byte {}, message 3", 8 + 2 * n))       // the place is named
   && o.contains("cut off"), "{o}");                                            // and what it looks like
  let z = [&t[..n], &vec![0; 4096]].concat(); let o = go(&z);                   // zeros behind the first
  assert!(o.contains("message 2: 4096 bytes follow; 4096 zeros from byte") &&   // as a power loss
   o.contains("never written"), "{o}");                                         // leaves them
  let o = go(&[&z[..], &t].concat());                                           // data behind the zeros
  assert!(o.contains("then data again"), "{o}"); let _ = fs::remove_file(p); }  // is no such end
#[cfg(unix)] #[test] fn support_opens_no_link_and_no_pipe() {                   // ltrace is root: what may it read?
 let d = std::env::temp_dir().join(format!("ltrace-d{}", std::process::id()));  // a folder of its own
 fs::create_dir_all(&d).unwrap(); let at = |n: &str| d.join(n).display()        // its files by name
  .to_string(); fs::write(at("x"), "(`a;\"TOPSECRET\")\n").unwrap();            // a file, a link to it
 std::os::unix::fs::symlink(at("x"), at("1.crash.l")).unwrap();                 // under a crash file's name,
 assert!(Command::new("mkfifo").arg(at("2.crash.l")).status().unwrap()          // and a pipe that nobody
  .success()); let mut m = mask::Mask::default();                               // writes to
 let o = card::crash(d.to_str().unwrap(), &mut m).unwrap();                     // both named, neither read
 assert!(o.contains("a link, not followed") && o.contains("not a regular file") // and it returns
  && !o.contains("TOPSECRET"), "{o}"); for n in ["1.crash.l", "2.crash.l"] {    // the same for a file
  assert!(card::about(&at(n)).contains("not ")); }                              // that is only described
 let _ = fs::remove_dir_all(d); }                                               // gone
#[test] fn support_shows_no_password_of_a_link_or_a_key_column() {              // L takes a link with a scheme, an IPv6
 let d = std::env::temp_dir().join(format!("ltrace-k{}", std::process::id()));  // host or none, and prints a key column
 fs::create_dir_all(&d).unwrap(); let p = d.join("1.crash.l"); for s in [       // with | behind its name
  "hopen `:tcps://[::1]:5010:joe:hunTer2x", "tcps://:5010:joe:hunTer2x",        // as a symbol, bare in a log,
  "h:hopen`:tcps://:5010:joe:hunTer2x",                                         // without a host,
  "hopen `$\":tcp://[::1]:5010:joe:hunTer2x\"",                                 // as a string;
  "id pw      | v\n------------| -\njoe hunTer2x| 1",                           // a table as L prints it
  "([pw:enlist\"hunTer2x\"]v:enlist 1)"] {                                      // and as q
  let mut m = mask::Mask::default(); let q = s.replace('"', "\\\"");            // a crash file: L quotes a text
  fs::write(&p, format!("(`f;\"\";\"{{{q}}}\")\n(`a;\"{q}\";-11;0;1)\n{s}\n"))  // a function, a parameter, and a
   .unwrap(); let c = card::crash(d.to_str().unwrap(), &mut m).unwrap();        // line as no L writes one
  fs::write(&p, s).unwrap(); let o = card::output(vec![("o".into(),             // what L printed
   er(File::open(&p), ""))], &mut m).unwrap(); let k = m.stack(&format!(        // the q stack; a query, an error
   "f;{{{s}}};g")); let t = m.text(s); let e = m.error(&format!("conn: {s}"));  // with a text behind it
  for x in [c, o, k, t, e, m.line(s), m.head(s, 47), m.path(s)] { assert!(!x    // each road, and the gate alone:
   .contains("hunTer") && !x.contains("joe") && x.contains("***"), "{x}"); } }  // a length and a number
 let _ = fs::remove_dir_all(d); }                                               // gone
#[test] fn support_reads_the_links_of_l_and_opens_no_file_by_a_bad_number() {   // what ss prints, line by line
 let mut m = mask::Mask::default(); let u = concat!(                            // both ends of a Unix link, a TCP link:
  "u_str ESTAB 0 5 /t/a 7 * 8 users:((\"L\",pid=41,fd=3))\n",                   // L has handle 3 here, 5 bytes unsent;
  "u_str ESTAB 9 0 * 8 * 7 users:((\"c\",pid=../self,fd=4))\n",                 // the peer, its number no number
  "tcp CLOSE-WAIT 1 0 10.0.0.1:5 10.0.0.2:6 users:((\"L\",pid=41,fd=9))\n",     // a link the peer has closed
  "u_str LISTEN 0 128 /t/b 91827 c 9 * 0 users:((\"L\",pid=41,fd=5))\n");       // a path of three words
 let o = card::links(u, 41, &mut m).unwrap(); for w in [                        // each figure stands in its place,
  "u_str ESTAB 0 5 ***4#1 7 * 8 fd 3\n", "pid ?, state ?, 9 bytes unread",      // no file is opened for the peer,
  "tcp CLOSE-WAIT 1 0 ***10#", " fd 9\n", "u_str LISTEN 0 128 ***", " fd 5\n"]  // the kinds and states are words
 { assert!(o.contains(w), "{w}\n{o}"); } assert!(!o.contains("91827"), "{o}");  // and no part of a path is shown;
 for l in o.lines() { assert_eq!(m.line(l), l); }                               // the gate lets each line pass
 for (s, w) in [("12%", "12%"), ("-", "-"), ("*", "*"), ("a b", "***3#9")] {    // a figure, a sign for none;
  assert_eq!(m.fig(s).split('#').next(), w.split('#').next()); } }              // anything else is a text
#[test] fn support_reads_a_long_log_in_pieces() {                               // no healthy log is called broken
 let f = std::env::temp_dir().join(format!("ltrace-w{}.log",                    // because a piece ends
  std::process::id())); let p = f.to_str().unwrap();                            // inside a message
 let one = [&[0, 0, 3, 0, 0, 0, 245][..], b"upd\0", &[245], b"t\0",             // (`upd;`t;1 2)
  &[7, 0, 2, 0, 0, 0], &[9; 16]].concat(); let n = one.len();                   // as L writes it
 let hd = [255, 1, 0, 0, 0, 0, 0, 0]; let mut m = mask::Mask::default();        // the head
 for w in [n, n + 1, 2 * n - 1, 5 * n, 1 << 20] { fs::write(p, [&hd[..],        // pieces of many sizes
  &one.repeat(40)].concat()).unwrap(); let o = card::log(p, &mut m, w)          // over forty messages:
   .unwrap(); assert!(o.contains("whole: 40 messages"), "{w} {o}");             // all of them
  fs::write(p, [&hd[..], &one.repeat(39), &one[..n - 3]].concat()).unwrap();    // and a torn end is found
  let o = card::log(p, &mut m, w).unwrap(); assert!(o.contains(&format!(        // at its place
   "BREAKS at byte {}, message 40: {} bytes", 8 + 39 * n, n - 3)), "{o}"); }    // in each of them
 fs::write(p, "x\nuser password\n-------------\n\njoe  hunTer2x\n\n'2 end")     // L's output: a table with
  .unwrap(); let o = card::output(vec![("o".into(), er(File::open(p), ""))],    // such a column
   &mut m).unwrap(); assert!(!o.contains("hun") && o.contains("***"), "{o}");   // is shown as lengths
 fs::write(p, "").unwrap(); let o = card::output(vec![("o".into(),              // empty output
  er(File::open(p), ""))], &mut m).unwrap();                                    // says so,
 assert_eq!(o, "***1#3\n(nothing)\n");                                          // under its name
 let _ = fs::remove_file(p); }                                                  // gone
                                                                                // Logs as L itself wrote them (h enlist on a file handle; CLIENT: -l), in hex.
const ENUM: &str = concat!(                                                     // k$`q; k$`p`q; a table with such a column
 "ff01000000000000000003000000f575706400f57400ec6b00010000000000030000",        //
 "00f575706400f57400146b0000020000000000000001000000000003000000f57570",        //
 "6400f574006200630b000200000073007600000002000000146b0000020000000000",        //
 "00000100000007000200000001000000000000000200000000000000");                   //
const NILMID: &str = concat!(                                                   // (`upd;`t;1 2); (); the first again
 "ff01000000000000000003000000f575706400f57400070002000000010000000000",        //
 "00000200000000000000000000000000000003000000f575706400f5740007000200",        //
 "000001000000000000000200000000000000");                                       //
const NILEND: &str = concat!(                                                   // (`upd;`t;1 2); () by h enlist: L stops at 44
 "ff01000000000000000003000000f575706400f57400070002000000010000000000",        //
 "00000200000000000000000000000000");                                           //
const CLIENT: &str = concat!(                                                   // (`upd;`t;1 2); a () from a client, -l
 "ff01000000000000000003000000f575706400f57400070002000000010000000000",        //
 "00000200000000000000000100000000");                                           //
fn hex(s: &str) -> Vec<u8> { (0..s.len()).step_by(2).map(|i|                    // a log's bytes,
 u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() }                     // as on the disk
fn judge(tag: &str, b: &[u8], win: usize) -> String {                           // what card says of
 let f = std::env::temp_dir().join(format!("ltrace-{tag}{}.log",                // these bytes in a
  std::process::id())); fs::write(&f, b).unwrap();                              // file of their own,
 let o = card::log(f.to_str().unwrap(), &mut mask::Mask::default(), win)        // read in pieces
  .unwrap(); let _ = fs::remove_file(f); o }                                    // of win bytes
#[test] fn support_reads_the_enumerations_that_l_writes() {                     // 4 bytes a value
 let o = judge("e", &hex(ENUM), 1 << 20);                                       // atom, list, column
 assert!(o.contains("whole: 3 messages, 130 bytes"), "{o}"); }                  // all read
#[test] fn support_takes_zeros_as_l_replays_them() {                            // () is six zeros
 let (mid, client) = (hex(NILMID), hex(CLIENT));                                // healthy logs, the
 for w in [1 << 20, 50, 90] { let o = judge("m", &mid, w);                      // first also in pieces
  assert!(o.contains("whole: 3 messages, 86 bytes"), "{w} {o}"); }              // () before a list
 let o = judge("c", &client, 1 << 20);                                          // () at the end, as
 assert!(o.contains("whole: 2 messages, 50 bytes"), "{o}");                     // -l logs it
 let o = judge("n", &hex(NILEND), 1 << 20);                                     // L's own -11!(-2)
 assert!(o.contains("BREAKS at byte 44, message 2: 6 bytes"), "{o}");           // stops here too
 let one = &mid[8..44]; let head = &mid[..44];                                  // the head, a message
 for w in [1 << 20, 50, 90] {                                                   // a piece may end
  for n in [3, 7, 60, 100, 383, 384, 4096] {                                    // in zeros. A file
   let o = judge("z", &[head, &vec![0; n]].concat(), w);                        // made longer and
   let e = format!("BREAKS at byte 44, message 2: {n} bytes");                  // not written: from
   assert!(o.contains(&e), "{w} {o}"); }                                        // byte 44 on
  for n in [384, 512] {                                                         // a hole in the middle,
   let o = judge("h", &[head, &vec![0; n], one].concat(), w);                   // the smallest too:
   assert!(o.contains("BREAKS at byte 44, message 2"), "{w} {o}");              // never "whole";
   let e = format!("{} zeros from byte 44", n + 2);                             // (2 of the next one)
   assert!(w < 384 || o.contains(&e) && o.contains("then data again"),          // its size, if a piece
    "{o}"); } }                                                                 // can hold it
 let o = judge("t", &[head, &one[..20]].concat(), 1 << 20);                     // and a message cut
 assert!(o.contains("BREAKS at byte 44, message 2: 20 bytes"), "{o}"); }        // in the middle
#[test] fn support_reads_a_message_before_l_frees_it() {                        // the recipe: S1 and
 let part = |a: &str, z: &str| support::BT.split(a).nth(1).unwrap()             // evl1 free the
  .split(z).next().unwrap(); let done = part("l:eval__done\n", "\nEND");        // message before
 let start = part("l:eval__start\n", "\nusdt:");                                // the done fires, so
 assert!(!done.contains("uptr(") && start.contains("str(uptr($m)"), "{done}");  // only the start reads;
 assert!(start.contains("@lt[tid, $d] ="));                                     // by thread and depth
 assert!(done.contains("delete(@lt, (tid, $d))")); }                            // and is let go
#[test] fn support_writes_over_no_file_and_no_link() {                          // what appears at the
 let me = std::process::id();                                                   // name stays as it is
let put = |f, n: &str| support::write(f, n, "", &[], &[], &Default::default()); // and is not called
 let (f, n) = support::save(&format!("ut-file{me}")).unwrap();                  // the support file
 let _ = fs::remove_file(&n); fs::write(&n, "mine").unwrap();                   // a file that another
 let r = put(f, &n); let kept = fs::read_to_string(&n);                         // put there meanwhile
 let _ = fs::remove_file(&n); assert_eq!(kept.unwrap(), "mine");                // is not written,
 assert!(r.is_err());                                                           // and we say so
 let (f, n) = support::save(&format!("ut-link{me}")).unwrap();                  // or a link
 let _ = fs::remove_file(&n);                                                   // to nowhere
 std::os::unix::fs::symlink("ut-nowhere", &n).unwrap(); let r = put(f, &n);     // is not followed
 let link = fs::symlink_metadata(&n).unwrap().is_symlink();                     // and not taken away
 let _ = fs::remove_file(&n); assert!(link && r.is_err()); }                    // either
#[test] fn support_leaves_no_half_file_after_an_error() {                       // a write that fails:
 let me = std::process::id();                                                   // a file open only for
let put = |f, n: &str| support::write(f, n, "", &[], &[], &Default::default()); // reading, as on a
 let (_, n) = support::save(&format!("ut-half{me}")).unwrap();                  // full disk
 let r = put(File::open(&n).unwrap(), &n); let left = fs::exists(&n).unwrap();  // ours is gone
 let _ = fs::remove_file(&n); assert!(r.is_err() && !left);                     // with the error;
 let (f, n) = support::save(&format!("ut-good{me}")).unwrap();                  // a good one stays
 let r = put(f, &n); let s = fs::read_to_string(&n);                            // with its text,
 let _ = fs::remove_file(&n); assert!(r.is_ok()                                 // no error,
  && s.unwrap().starts_with("ltrace support file")); }                          // from its head on
#[test] fn support_names_as_many_links_as_it_shows() {                          // conns send < 4000 rows
 use support::{Rec1, body, rec1}; let c = |t: String| rec1(t.as_bytes())        // as the tracer
  .unwrap(); let lost = "not whole: the tracer lost rows";                      // prints them: sent,
 for (sent, told, word) in [(1500, 1500, ""), (3999, 5000, "the first 3999"),   // told by L; what
  (100, 5000, lost), (3998, 5000, lost), (99, 100, lost)] {                     // the contents say
  let mut r: Vec<Rec1> = (0..sent).map(|i| c(format!(                           // one open a row
   "\x1eO\x1f09:30:00\x1fh\x1f1\x1f0\x1f{i}\x1fjoe"))).collect();               // (time, peer, ...)
  r.push(c(format!("\x1eN\x1fO\x1f{told}")));                                   // and how many came
  let b = body(&r, &[], &mut mask::Mask::default(), 1);                         // the parts of the file
  let p = b.iter().find(|p| p.0 == "links").unwrap();                           // the one of the links:
  let seen = p.2.as_ref().unwrap().matches(" opened ").count();                 // its word, its rows
  assert_eq!((p.3, seen), (word, sent)); } }                                    // both are true
