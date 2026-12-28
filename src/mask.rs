//! mask: no text that comes from outside reaches the support file. Two walls:
//! what is read from L, its files or the system goes in through text(), as a
//! length and a counted number; and line() lets only words of this list out.
use std::{collections::{HashMap, HashSet}, hash::BuildHasher};                  // sets of words, numbers of texts
const OWN: [&str; 6] = [include_str!("support.rs"), include_str!("card.rs"),    // the words ltrace itself writes: its
 include_str!("../recipes/why.inc"), ERR, NAMES, concat!("No such file or ",    // sources; L's reasons;
 "directory Is a Permission denied Input output error os Not not support ",     // the system's errors
 "invalid")];                                                                   //
const NAMES: &str = concat!("fcw mc fkp frp mx sd et mg sym x4pc sh num mask ", // L's locks and codecs;
 "affine packed frame raw mixed delta split topology bits const direct dict ",  // ss: kinds, states
 "u_str u_dgr u_seq tcp ESTAB LISTEN UNCONN SYN SENT RECV FIN WAIT TIME ",      //
 "CLOSE LAST ACK CLOSING");                                                     //
const ERR: &str = concat!("nyi type length rank value parse stack cond attr ",  // the errors that L raises, whole
 "access mismatch domain splay limit timeout wsfull x4 w24 os from by insert ", //
 "select noamend noupdate badmsg badtail trunc rcv snd close conn poll stop ",  //
 "par part s-fail u-fail fdi fdi-write qipc rdma cd lwrite ",                   //
 "hopen_fail json lz view loop fork frame sys null fuse elim adict ",           //
 "native-dec native-len");                                                      //
pub struct Mask { own: HashSet<String>, seen: HashMap<u64, usize> }             // words that may go out; the texts met
fn words(s: &str) -> impl Iterator<Item = &str> { s.split(|c: char|             // the words of a line
 !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()) }                  // (signs alone are none)
fn num(w: &str) -> bool { w.bytes().all(|c| c.is_ascii_digit()) || w            // a number,
 .strip_prefix("0x").is_some_and(|x| x.bytes().all(|c| c                        // an address
 .is_ascii_hexdigit())) }                                                       // in hex
impl Default for Mask { fn default() -> Self { Mask { seen: [].into(), own: OWN // the list as it starts
 .iter().flat_map(|s| words(s)).map(|w| w.strip_prefix('n').filter(|w| w        // is fixed when ltrace is built
  .starts_with(char::is_uppercase)).unwrap_or(w).into()).collect() } } }        // (a \nWord of a source is a Word)
impl Mask {                                                                     // what every part of the file calls
 pub fn text(&mut self, s: &str) -> String { if s.is_empty() { return           // a text from outside: its length and
  s.into(); } let (k, n) = (self.seen.hasher().hash_one(s), self.seen           // its number in this file; the same
   .len() + 1); let c = s.chars().count(); if n > 1 << 20 && !self.seen         // text has the same one. The number
   .contains_key(&k) { return format!("***{c}"); }                              // is counted, it says nothing of the
  format!("***{c}#{}", self.seen.entry(k).or_insert(n)) }                       // text; a million of them are enough
 pub fn head(&mut self, s: &str, n: usize) -> String { let b = s.as_bytes();    // a text by its first n bytes: probes
  self.text(&String::from_utf8_lossy(&b[..b.len().min(n)])) }                   // cut it there, so its number is one
 pub fn fig(&mut self, s: &str) -> String { if ["*", "-", "?"].contains(&s)     // a figure in a table of the system:
  || s.trim_end_matches('%').bytes().all(|c| c.is_ascii_digit()) { s.into()     // digits, or its sign for none;
  } else { self.text(s) } }                                                     // anything else there is a text
 pub fn path(&mut self, s: &str) -> String { s.split('/').map(|w| self          // a path, name by name: what lies in
  .text(w)).collect::<Vec<_>>().join("/") }                                     // one folder is still seen
 pub fn know(&mut self, s: &str) -> String { self.own.extend(words(s)           // what the kernel, the CPU or a build
  .map(Into::into)); s.into() }                                                 // id says of itself may go out
 pub fn error(&mut self, s: &str) -> String { let (h, t) = s.split_once(": ")   // an error: L's own word, and
  .unwrap_or((s, "")); if !ERR.split_whitespace().any(|w| w == h) { return      // what stands behind it as a text;
   self.text(s); }                                                              // any other error can be
  if t.is_empty() { h.into() } else { format!("{h}: {}", self.text(t)) } }      // the user's: a text
 pub fn stack(&mut self, s: &str) -> String { s.split(';').map(|f| self         // L's q stack: f;{text};g. L writes
  .frame(f)).collect::<Vec<_>>().join(";") }                                    // no other ; into it
 pub fn frame(&mut self, f: &str) -> String { if ["(top level)", "(worker)",    // one of them: L's own word,
  "(anonymous)", "[deeper]", "[bad frame]", "[no frame root]"].contains(&f) ||  // the sampler's,
  f.starts_with(|c: char| c.is_alphabetic() || c == '.') && f.chars().all(|c|   // the name of a function,
   c.is_alphanumeric() || c == '_' || c == '.') { return self.know(f); }        // which may go out;
  self.head(f, 47) }                                                            // a function without one is a text
 pub fn line(&self, s: &str) -> String { s.split_inclusive(char::is_whitespace) // THE GATE: every line of the file.
  .map(|r| { let w = r.trim_end(); if words(w).all(|x| num(x) || self.own       // A run up to a blank goes out if its
   .contains(x)) { r.into() } else { format!("***{}", &r[w.len()..]) } })       // words are on the list or numbers,
  .collect() } }                                                                // else ***
