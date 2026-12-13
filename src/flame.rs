//! flame: a recipe's folded section, as folded stacks or an SVG flame graph.
use super::{Res, er}; use std::collections::BTreeMap; use std::fmt::Write;      // Res/er: main's error text
use std::io::Read; type Rows = BTreeMap<Vec<String>, u64>;                      // path root-first -> weight
pub struct Sec { pub u: String, t: String, pub n: u64, pub rw: Rows }           // unit, title, kernel total, rows
fn cl(s: &str) -> String { s.chars().map(|c| if c == ';' || c.is_control()      // a frame: ';' or a control byte
 { ' ' } else { c }).collect::<String>().trim().into() }                        // cannot split a folded line
pub fn fold(tx: &str) -> Res<Sec> { let mut ix = tx.match_indices(              // exactly one section, or
 "== folded ").map(|m| m.0); let no = || "fold: want one folded section";       // help RECIPE says which print
 let (Some(i), None) = (ix.next(), ix.next()) else { return Err(no().into()) }; // none / two is an error
 let (hd, bd) = tx[i + 10..].split_once('\n').ok_or_else(no)?;                  // "UNIT total T: TITLE"
 let (u, r) = hd.split_once(" total ").ok_or_else(no)?;                         // unit word, then the total
 let (n, t) = r.split_once(": ").ok_or_else(no)?; let mut rw = Rows::new();     // an in-kernel count, title
 let e = bd.rfind("== end").filter(|&e| e < 1 || bd.as_bytes()[e - 1] == 10)    // a run cut short has no
  .ok_or("fold: no '== end': the run was cut short")?;                          // terminator: refuse it
 for r in bd[..e].split('\x1e').skip(1) { let mut qs = r.split('\x1f');         // RS row, US-led q frames
  let mut ln = qs.next().unwrap_or("").lines(); let (w, rt) = ln.next()         // "W ROOT;ROOT", then the
   .unwrap_or("").split_once(' ').unwrap_or(("", ""));                          // kernel stack, leaf first
  let p = rt.split(';').map(cl).chain(qs.rev().map(cl)).chain(ln.rev().map(     // root-first: roots, q frames
   |k| cl(k.split('+').next().unwrap_or(k)))).filter(|f| !f.is_empty());        // outermost first, kernel; +off
  *rw.entry(p.collect()).or_insert(0) += er(w.parse::<u64>(), "weight")?; }     // cut so frames merge
 Ok(Sec { u: u.into(), t: t.into(), n: er(n.parse(), "fold: total")?, rw }) }   // duplicates merged, sorted
fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;")        // XML text and attributes
 .replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;") }         // q text is any byte
fn dc(v: u64, d: u64) -> String { let p = d.ilog10() as usize;                  // v / d with log10(d) decimals,
 if d < 2 { v.to_string() } else { format!("{}.{:0p$}", v / d, v % d) } }       // integers only: float Display
pub fn svg(s: &Sec) -> String { let x = s.rw.values().sum::<u64>().max(1);      // costs 40 KB of .text; x: all
 let px = |a: u64| (u128::from(a) * 11800 / u128::from(x)) as u64 + 100;        // a's x in 0.1 px: 1180 wide
 let h = 16 * s.rw.keys().map(Vec::len).max().unwrap_or(0) + 64;                // 16 px a row
 let (un, dv) = if s.u == "ns" { ("ms", 1000) } else { (s.u.as_str(), 1) };     // ns read as ms, 3 places
 let hu = match s.u.as_str() { "samples" => 0, "ns" => 200, "waits" => 260,     // hue by unit: CPU warm,
  _ => 90 }; let mut o = format!(concat!("<svg xmlns=\"http://www.w3.org/",     // blocked blue, waits purple,
  "2000/svg\" width=\"1200\" height=\"{}\" font-family=\"monospace\" ",         // memory green; no script:
  "font-size=\"12\"><text x=\"10\" y=\"20\" font-size=\"15\">{}</text>",        // a frame's <title> is its
  "<text x=\"10\" y=\"38\">{} {} in all{}</text>"), h, esc(&s.t),               // hover
  dc(x / dv, dv), un, if x < s.n { format!("; {}% of the total is not drawn",   // the integrity total: rows
  (s.n - x) * 100 / s.n) + " (a map was full)" } else { String::new() });       // lost to a full map are said
 let mut bar = |l: usize, n: &str, a: u64, b: u64| { let w = px(b) - px(a);     // one frame [a, b) at depth l,
  if w < 1 { return; } let (bx, by) = (px(a), h - 16 * l - 20);                 // < 0.1 px: a long tail adds
  let c = n.bytes().fold(2166136261u32, |v, c| (v ^ u32::from(c))               // no bytes; FNV: a name keeps
   .wrapping_mul(16777619)) % 40 + hu; let f = (w / 73) as usize;               // its colour; f chars fit
  let lb: String = if n.chars().count() <= f { n.into() } else if f > 2 {       // the label, cut with ".."
   n.chars().take(f - 2).collect::<String>() + ".." } else { String::new() };   // to the bar's width
  let _ = write!(o, concat!("<g><title>{} ({} {}, {}%)</title><rect x=\"{}\" ", // hover: name, weight, %;
   "y=\"{}\" width=\"{}\" height=\"15\" fill=\"hsl({},70%,62%)\"/><text ",      // the bar, its hue, its
   "x=\"{}\" y=\"{}\">{}</text></g>"), esc(n), dc((b - a) / dv, dv), un,        // label inset 3 px (each
   dc((b - a) * 10000 / x, 100), dc(bx, 10), by, dc(w, 10), c, dc(bx + 30, 10), // <g> closed on its own
   by + 11, esc(&lb)); };                                                       // line of output)
 let (mut st, mut a, mut pv) = (Vec::<(&str, u64)>::new(), 0, &[][..]);         // flamegraph.pl's flow: the
 for (p, v) in &s.rw { let c = pv.iter().zip(p).take_while(|(x, y)| x == y)     // sorted paths share a prefix;
  .count(); while st.len() > c { let (n, b) = st.pop().unwrap_or_default();     // a frame past it closes here,
   bar(st.len() + 1, n, b, a); } st.extend(p[c..].iter().map(|f| (f.as_str(),   // each new one opens: no tree
   a))); a += v; pv = p; } while let Some((n, b)) = st.pop() {                  // is built
  bar(st.len() + 1, n, b, a); } bar(0, "all", 0, a); o + "</svg>\n" }           // the root, full width
pub fn run(sv: bool, f: Option<&str>) -> Res { let mut b = vec![];              // fold or svg FILE|stdin: no
 er(match f { Some(p) => std::fs::File::open(p).and_then(|h| h.take(1 << 26)    // root, no L; 64 MiB at most:
  .read_to_end(&mut b)), None => std::io::stdin().take(1 << 26).read_to_end(    // a pipe from a run, the
  &mut b) }, f.unwrap_or("stdin"))?; let s = fold(&String::from_utf8_lossy(     // tracer's own lines pass;
  &b))?; if sv { print!("{}", svg(&s)); } else { for (p, w) in &s.rw {          // svg, or folded: "a;b;c W",
  println!("{} {w}", p.join(";")); } } Ok(()) }                                 // merged, sorted
