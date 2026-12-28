// frames.inc - the q-frame walk ltrace pastes where a recipe says L_WALK.
// No probe fires where a sampler stops a thread, so this reads the thread's q
// frames itself, from the frame root L exports (the l_frames symbol):
// ltrace puts its address in L_FRAMES (0: this L has none). It is the
// walk L's own crash handler takes for its q backtrace, step for step and bounded: 32 slots,
// 6 frames kept, each read checked. Out: $q0 innermost .. $q5 (48 bytes of
// each lambda's text), $q6 "[deeper]" when more were seen, or "[bad frame]".
// Its own locals start with $f, so they meet none of the recipe's.
// They start from @fz, the empty string that the recipe's BEGIN sets, and not
// from "": then the compiler knows their bytes and clears them in the key by one
// fill. A fill of more than 128 stores becomes a call of memset, which BPF has
// not, and bpftrace says "The produced ELF is not a valid BPF object".
$q0 = @fz; $q1 = @fz; $q2 = @fz; $q3 = @fz; $q4 = @fz; $q5 = @fz; $q6 = @fz; $fk = 0;
if (L_FRAMES == 0) { $q0 = "[no frame root]"; }
else {
  $fy = has_key(@ys, tid) ? @ys[tid] : 1;
  if ($fy == 1) {   // this thread's slot: tid at 16+16i, its frame stack at 24+16i; kept once found
    if (*(int64*)uptr(L_FRAMES) == 1 && *(int64*)uptr(L_FRAMES + 8) == 64) {   // a root of version 1, 64 slots
      for ($fi : 0..64) {
        if (*(int64*)uptr(L_FRAMES + 16 + 16 * $fi) == tid) { $fy = *(int64*)uptr(L_FRAMES + 24 + 16 * $fi); @ys[tid] = $fy; }
      }
    }
  }
  $fbad = ($fy == 1 || ($fy & 7) != 0) ? 1 : 0;   // 1: not registered yet (looked up again next time)
  $fb = $fy + 16; $fw = $fb + 8 * (int64)*(int32*)uptr($fy + 8) + *(int64*)uptr($fy) + 8;   // one past the top slot
  if ($fw > $fb + 48136) { $fbad = 1; }   // the top is inside the stack's 6016 slots
  for ($fs : 0..32) {   // bpf_loop: the verifier checks the body once
    if ($fbad || $fw <= $fb + 8) { break; }
    $fw -= 8;
    $fe = *(int64*)uptr($fw);
    if ($fe & 1) {   // a redirect: go on at the slot it names
      $fw = $fe - 1;
      if ($fw <= $fb || $fw >= $fb + 48128 || ($fw & 7) != 0) { $fbad = 1; break; }
      $fe = *(int64*)uptr($fw);
    }
    if ($fe == 0) { continue; }   // a barrier
    $fx = *(int64*)uptr(*(int64*)uptr($fe));   // the frame's argv[0]: its function
    if ($fx == 0 || ($fx >> 58) != 0 || *(int16*)uptr($fx - 28) != 100) { break; }   // not a lambda: the walk ends
    $fc = *(int64*)uptr($fx - 24); $ft = *(int64*)uptr($fx + 8 * $fc - 8);   // its last child is its text
    if ($fc < 1 || $fc > 64 || $ft == 0 || ($ft >> 58) != 0 || *(int16*)uptr($ft - 28) != 10) { $fbad = 1; break; }
    $fl = *(int64*)uptr($ft - 24);
    if ($fl < 0 || $fl > 4096) { $fbad = 1; break; }
    if ($fl > 0) {   // no text: L's own wrapper, skipped as L's q stacks skip it
      $fl = $fl > 48 ? 48 : $fl;
      if ($fk == 0) { $q0 = str(uptr($ft), $fl + 1); } else if ($fk == 1) { $q1 = str(uptr($ft), $fl + 1); }
      else if ($fk == 2) { $q2 = str(uptr($ft), $fl + 1); } else if ($fk == 3) { $q3 = str(uptr($ft), $fl + 1); }
      else if ($fk == 4) { $q4 = str(uptr($ft), $fl + 1); } else if ($fk == 5) { $q5 = str(uptr($ft), $fl + 1); }
      else { $q6 = "[deeper]"; }
      $fk++;
    }
  }
  if ($fbad) { $q6 = "[bad frame]"; }
  else if ($fk == 0) { if (tid == pid) { $q0 = "(top level)"; } else { $q0 = "(worker)"; } }
}
