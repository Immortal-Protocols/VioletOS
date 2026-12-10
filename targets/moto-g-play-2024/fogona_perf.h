/* Modular Fogona hardware performance telemetry, 8-core load meters,
 * and 120 Hz hardware-timer touch replay for USB diagnostics (`fogona_supervisor.h`).
 * Included after capability-mapping functions in `targets/moto-g-play-2024/fogona_supervisor.h`
 * so `tools/cap_verify` keeps identical extraction of all hardware/service caps. */
#pragma once

enum {
  FG_TOUCH_REPLAY_MAX = 1024,
  FG_LM_CORES = 8,
  FG_LM_WINDOW_US = 2000,
  FG_LM_FAST_WINDOW_US = 1000,
  FG_LM_GAP_US = 3,
  FG_LM_IDLE_MS = 100,
  FG_LM_FAST_MS = 20,
  FG_DISP_PERF_OFF = 450,
  FG_DISP_PERF_MAGIC = 0x44504631u, /* "DPF1" */
  FG_GPU_PERF_OFF = 0x80u,          /* offset inside FgGpuHandoff page */
  FG_GPU_PERF_MAGIC = 0x47504631u,  /* "GPF1" */
  FG_PERF_SNAP_MAGIC = 0x50464731u, /* "PFG1" */
  FG_PERF_SNAP_VER = 1u,
};

struct fg_touch_step {
  unsigned dt_us;
  unsigned short x;
  unsigned short y_down; /* bit 15 = down, bits 14:0 = y */
};

struct fg_core_load {
  volatile unsigned seq;
  volatile unsigned runs;
  volatile unsigned long long window;
  volatile unsigned long long busy;
};

struct fg_perf_snapshot {
  unsigned magic;
  unsigned version;
  unsigned size_bytes;
  unsigned num_cores;
  unsigned long long cntvct_now;
  unsigned long long cntfrq;
  unsigned long long reset_cntvct;
  unsigned tk_ticks;
  unsigned usb_polls;
  unsigned usb_ep0_err;
  unsigned usb_reset;
  unsigned touch_irqs;
  unsigned touch_ring_wr;
  unsigned touch_ok;
  unsigned touch_err;
  unsigned touch_irq_lo;
  unsigned replay_active;
  unsigned replay_idx;
  unsigned replay_count;
  unsigned replay_max_gap_us;
  unsigned replay_last_err_us;
  unsigned replay_elapsed_us;
  unsigned little_mhz;
  unsigned big_mhz;
  int big_temp_mc;
  int little_temp_mc;
  unsigned disp_seq;
  unsigned disp_flips_all;
  unsigned disp_irqs_all;
  unsigned disp_zc_flips;
  unsigned disp_gpu_blits;
  unsigned disp_beam_none;
  unsigned disp_beam_late;
  unsigned disp_beam_forced;
  unsigned disp_scan;
  unsigned disp_cnt_en;
  unsigned disp_budget_frames;
  unsigned disp_budget_over;
  unsigned disp_budget_max_ticks;
  unsigned disp_budget_pixels_kib;
  unsigned disp_ticks_per_ms;
  unsigned disp_clean_count;
  unsigned disp_clean_us_sum;
  unsigned disp_clean_us_max;
  unsigned disp_gpu_blit_count;
  unsigned disp_gpu_blit_us_sum;
  unsigned disp_gpu_blit_us_max;
  unsigned disp_cpu_copy_count;
  unsigned disp_cpu_copy_us_sum;
  unsigned disp_cpu_copy_us_max;
  unsigned disp_touch_to_commit_count;
  unsigned disp_touch_to_commit_us_sum;
  unsigned disp_touch_to_commit_us_max;
  unsigned disp_touch_to_flip_count;
  unsigned disp_touch_to_flip_us_sum;
  unsigned disp_touch_to_flip_us_max;
  unsigned disp_vsync_flip_count;
  unsigned disp_vsync_flip_us_sum;
  unsigned disp_vsync_flip_us_max;
  unsigned disp_budget_us_sum;
  unsigned disp_last_touch_ticks;
  unsigned disp_last_flip_ticks;
  unsigned disp_touch_to_flip_hist[8];
  unsigned disp_touch_to_commit_hist[8];
  unsigned disp_gpu_blit_hist[8];
  unsigned disp_clean_hist[8];
  unsigned gpu_ops;
  unsigned gpu_blit_count;
  unsigned gpu_blit_us_sum;
  unsigned gpu_blit_us_max;
  unsigned gpu_submit_count;
  unsigned gpu_wait_count;
  unsigned gpu_wait_us_sum;
  unsigned gpu_wait_us_max;
  unsigned gpu_irq_count;
  unsigned gpu_yield_count;
  unsigned gpu_faults;
  unsigned gpu_ticks_per_ms;
  unsigned core_runs[FG_LM_CORES];
  unsigned long long core_window[FG_LM_CORES];
  unsigned long long core_busy[FG_LM_CORES];
};

static struct fg_touch_step fg_replay_steps[FG_TOUCH_REPLAY_MAX];
static volatile unsigned fg_replay_active, fg_replay_idx, fg_replay_count;
static volatile unsigned fg_replay_max_gap_us, fg_replay_last_err_us;
static volatile unsigned long long fg_replay_start_tick, fg_replay_end_tick, fg_replay_next_tick;
static volatile unsigned fg_inject_seq;
static volatile unsigned long long fg_usb_hot_until, fg_perf_fast_until, fg_perf_reset_tick;
static volatile unsigned fg_perf_fast_lm;

static volatile struct fg_core_load fg_core_loads[FG_LM_CORES];
static seL4_CPtr fg_lm_thread[FG_LM_CORES], fg_lm_ntfn[FG_LM_CORES];
static char fg_lm_stack[FG_LM_CORES][1024] __attribute__((aligned(16)));
static unsigned long long fg_lm_kicked;

static inline unsigned long long fg_perf_hz(void) {
  unsigned long long hz = vm_counter_frequency();
  return hz ? hz : 19200000ull;
}

static inline unsigned long long fg_us_to_ticks(unsigned us) {
  return ((unsigned long long)us * fg_perf_hz() + 999999ull) / 1000000ull;
}

static inline unsigned fg_ticks_to_us(unsigned long long dt) {
  return (unsigned)((dt * 1000000ull) / fg_perf_hz());
}

static void fg_touch_inject_one(unsigned x, unsigned y, unsigned down) {
  if (!fg_touch_mbox_mapped) return;
  volatile unsigned *mbox = (volatile unsigned *)FG_VA_TOUCH_MBOX;
  unsigned seq = fg_inject_seq + 1u;
  if (!seq) seq = 1u;
  fg_inject_seq = seq;
  mbox[2] = (unsigned)vm_counter();
  mbox[3] = 0x494e4a31u; /* "INJ1" */
  (void)seq;
  unsigned sample = (1u << 31) | ((down ? 1u : 0u) << 30) |
                    ((y & 0x7fffu) << 15) | (x & 0x7fffu);
  __atomic_store_n((unsigned *)FG_VA_TOUCH_MBOX, sample, __ATOMIC_RELEASE);
  seL4_CPtr note = fg_touch_inject_note;
  if (note) seL4_Signal(note);
}

static void fg_lm_run(unsigned core) {
  unsigned long long hz = fg_perf_hz();
  unsigned long long per_us = hz / 1000000ull;
  if (!per_us) per_us = 1;
  unsigned long long gap = (unsigned long long)FG_LM_GAP_US * per_us;
  volatile struct fg_core_load *load = &fg_core_loads[core];
  for (;;) {
    tk_wait(fg_lm_ntfn[core]);
    unsigned win_us = fg_perf_fast_lm ? FG_LM_FAST_WINDOW_US : FG_LM_WINDOW_US;
    unsigned long long window = (unsigned long long)win_us * per_us;
    unsigned long long start = vm_counter(), last = start, now = start, busy = 0;
    while ((now = vm_counter()) - start < window) {
      if (now - last > gap) busy += now - last;
      last = now;
    }
    if (now - last > gap) busy += now - last;
    load->seq++;
    __sync_synchronize();
    load->window += now - start;
    load->busy += busy;
    load->runs++;
    __sync_synchronize();
    load->seq++;
  }
}

static void fg_lm_main0(void) { fg_lm_run(0); }
static void fg_lm_main1(void) { fg_lm_run(1); }
static void fg_lm_main2(void) { fg_lm_run(2); }
static void fg_lm_main3(void) { fg_lm_run(3); }
static void fg_lm_main4(void) { fg_lm_run(4); }
static void fg_lm_main5(void) { fg_lm_run(5); }
static void fg_lm_main6(void) { fg_lm_run(6); }
static void fg_lm_main7(void) { fg_lm_run(7); }

static void fg_lm_start_one(unsigned core, void (*entry)(void)) {
  if (boot->empty.end - next_slot <= TK_SLOT_RESERVE + 16) return;
  seL4_CPtr ntfn = tk_make(seL4_NotificationObject);
  seL4_CPtr tcb = tk_make(seL4_TCBObject);
  if (!ntfn || !tcb) return;
  fg_core_loads[core].seq = fg_core_loads[core].runs = 0;
  fg_core_loads[core].window = fg_core_loads[core].busy = 0;
  if (seL4_TCB_Configure(tcb, 0, seL4_CapInitThreadCNode, 0, seL4_CapInitThreadVSpace, 0, 0, 0) ||
      seL4_TCB_SetPriority(tcb, seL4_CapInitThreadTCB, 1))
    return;
#ifdef CONFIG_ENABLE_SMP_SUPPORT
  if (seL4_TCB_SetAffinity(tcb, core)) return;
#endif
  fg_lm_ntfn[core] = ntfn;
  seL4_UserContext regs = {.pc = (seL4_Word)entry,
                           .sp = (seL4_Word)(fg_lm_stack[core] + sizeof(fg_lm_stack[core]))};
  if (seL4_TCB_WriteRegisters(tcb, 1, 0, sizeof(regs) / sizeof(seL4_Word), &regs)) {
    fg_lm_ntfn[core] = 0;
    return;
  }
  fg_lm_thread[core] = tcb;
}

static void fg_perf_start(void) {
  static void (*const entries[FG_LM_CORES])(void) = {
    fg_lm_main0, fg_lm_main1, fg_lm_main2, fg_lm_main3,
    fg_lm_main4, fg_lm_main5, fg_lm_main6, fg_lm_main7,
  };
  fg_replay_active = 0;
  fg_replay_idx = 0;
  fg_lm_kicked = 0;
  fg_perf_fast_lm = 0;
  fg_perf_reset_tick = vm_counter();
  for (unsigned c = 0; c < FG_LM_CORES; c++) {
    fg_lm_thread[c] = fg_lm_ntfn[c] = 0;
  }
  unsigned n = boot ? (unsigned)boot->numNodes : 1u;
  if (n > FG_LM_CORES) n = FG_LM_CORES;
  for (unsigned c = 0; c < n; c++) {
    fg_lm_start_one(c, entries[c]);
  }
}

static void fg_perf_stop(void) {
  fg_replay_active = 0;
  fg_perf_fast_lm = 0;
  for (unsigned c = 0; c < FG_LM_CORES; c++) {
    if (fg_lm_thread[c]) seL4_TCB_Suspend(fg_lm_thread[c]);
    fg_lm_thread[c] = fg_lm_ntfn[c] = 0;
  }
}

static void fg_perf_tk_tick(unsigned long long now) {
  unsigned long long hz = fg_perf_hz();
  /* Dispatch timestamped touch replay directly from timer thread (prio 255). */
  if (fg_replay_active) {
    unsigned safety = 0;
    while (fg_replay_active && fg_replay_idx < fg_replay_count &&
           (long long)(now - fg_replay_next_tick) >= 0 && safety++ < 8u) {
      unsigned i = fg_replay_idx;
      struct fg_touch_step st = fg_replay_steps[i];
      unsigned err_us = fg_ticks_to_us(now - fg_replay_next_tick);
      fg_replay_last_err_us = err_us;
      if (err_us > fg_replay_max_gap_us) fg_replay_max_gap_us = err_us;
      fg_touch_inject_one(st.x, st.y_down & 0x7fffu, (st.y_down >> 15) & 1u);
      i++;
      fg_replay_idx = i;
      if (i < fg_replay_count) {
        unsigned long long step_ticks = fg_us_to_ticks(fg_replay_steps[i].dt_us);
        if (!step_ticks) step_ticks = 1;
        unsigned long long next = fg_replay_next_tick + step_ticks;
        /* Clamp phase drift if timer overshot by > 2 steps. */
        if ((long long)(now - next) > (long long)(2u * step_ticks)) {
          next = now + step_ticks;
        }
        fg_replay_next_tick = next;
      } else {
        fg_replay_active = 0;
        fg_replay_end_tick = vm_counter();
      }
      now = vm_counter();
    }
  }
  /* Kick 8-core priority-1 load meters (20 ms during active bench, 100 ms idle). */
  unsigned fast = fg_replay_active || (fg_perf_fast_until && (long long)(fg_perf_fast_until - now) > 0);
  fg_perf_fast_lm = fast;
  unsigned long long every = ((unsigned long long)(fast ? FG_LM_FAST_MS : FG_LM_IDLE_MS) * hz) / 1000ull;
  if (!fg_lm_kicked || now - fg_lm_kicked >= every) {
    fg_lm_kicked = now;
    for (unsigned c = 0; c < FG_LM_CORES; c++) {
      if (fg_lm_ntfn[c]) tk_signal(fg_lm_ntfn[c]);
    }
  }
}

static unsigned fg_perf_tk_max_ticks(unsigned long long now, unsigned per_ms) {
  unsigned max_t = 5u * per_ms;
  if (fg_ep0_state != 0u || (fg_usb_hot_until && (long long)(fg_usb_hot_until - now) > 0)) {
    unsigned hot_t = per_ms / 4u;
    if (hot_t && hot_t < max_t) max_t = hot_t;
  }
  if (fg_replay_active && fg_replay_idx < fg_replay_count) {
    long long rem = (long long)(fg_replay_next_tick - now);
    unsigned r = rem <= 1 ? 1u : (unsigned)rem;
    if (!max_t || r < max_t) max_t = r;
  }
  return max_t;
}

static void fg_read_core_load(unsigned c, unsigned *runs_out,
                              unsigned long long *win_out, unsigned long long *busy_out) {
  volatile struct fg_core_load *l = &fg_core_loads[c];
  for (unsigned tries = 0; tries < 8u; tries++) {
    unsigned s1 = l->seq;
    if (s1 & 1u) continue;
    __sync_synchronize();
    unsigned r = l->runs;
    unsigned long long w = l->window;
    unsigned long long b = l->busy;
    __sync_synchronize();
    if (l->seq == s1) {
      *runs_out = r;
      *win_out = w;
      *busy_out = b;
      return;
    }
  }
  *runs_out = l->runs;
  *win_out = l->window;
  *busy_out = l->busy;
}

static void fg_fill_perf_snapshot(struct fg_perf_snapshot *s) {
  memset(s, 0, sizeof(*s));
  unsigned long long now = vm_counter();
  s->magic = FG_PERF_SNAP_MAGIC;
  s->version = FG_PERF_SNAP_VER;
  s->size_bytes = sizeof(*s);
  s->num_cores = boot ? (unsigned)boot->numNodes : 1u;
  s->cntvct_now = now;
  s->cntfrq = fg_perf_hz();
  s->reset_cntvct = fg_perf_reset_tick;
  s->tk_ticks = fg_tk_ticks;
  s->usb_polls = fg_usb_polls;
  s->usb_ep0_err = fg_usb_ep0_err;
  s->usb_reset = fg_trace->usb_reset;
  if (fg_touch_ring_mapped) {
    volatile const unsigned *tr = (volatile const unsigned *)FG_VA_TOUCH_RING;
    s->touch_ring_wr = tr[2];
    s->touch_irqs = tr[3];
  }
  if (fg_touch_mbox_mapped) {
    volatile const unsigned *tm = (volatile const unsigned *)(FG_VA_TOUCH_MBOX + 0x40ul);
    s->touch_ok = tm[2];
    s->touch_err = tm[3];
    s->touch_irq_lo = tm[4];
  }
  s->replay_active = fg_replay_active;
  s->replay_idx = fg_replay_idx;
  s->replay_count = fg_replay_count;
  s->replay_max_gap_us = fg_replay_max_gap_us;
  s->replay_last_err_us = fg_replay_last_err_us;
  if (fg_replay_start_tick) {
    unsigned long long end = fg_replay_active ? now : fg_replay_end_tick;
    if (end > fg_replay_start_tick) s->replay_elapsed_us = fg_ticks_to_us(end - fg_replay_start_tick);
  }
  if (fg_osm_mapped) {
    unsigned opp_l = 0, opp_b = 0;
    s->little_mhz = fg_osm_read(FG_VA_OSM_LITTLE, &opp_l);
    s->big_mhz = fg_osm_read(FG_VA_OSM_BIG, &opp_b);
  }
  if (fg_tsens_mapped) {
    int big_max = 0, little_mc = 0;
    if (fg_tsens_big_max_mc(&big_max)) s->big_temp_mc = big_max;
    if (fg_tsens_read_mc(12u, &little_mc)) s->little_temp_mc = little_mc;
  }
  if (fg_disp_status_mapped && fg_disp_status) {
    volatile const unsigned *ds = fg_disp_status;
    s->disp_seq = ds[1];
    s->disp_flips_all = ds[13];
    s->disp_irqs_all = ds[14];
    s->disp_zc_flips = ds[441];
    s->disp_gpu_blits = ds[442];
    s->disp_beam_none = ds[445];
    s->disp_beam_late = ds[446];
    s->disp_beam_forced = ds[447];
    s->disp_scan = ds[448];
    s->disp_cnt_en = ds[449];
    s->disp_budget_frames = ds[7];
    s->disp_budget_over = ds[8];
    s->disp_budget_max_ticks = ds[10];
    s->disp_budget_pixels_kib = ds[12];
    if (ds[FG_DISP_PERF_OFF] == FG_DISP_PERF_MAGIC) {
      s->disp_ticks_per_ms = ds[451];
      s->disp_clean_count = ds[452];
      s->disp_clean_us_sum = ds[453];
      s->disp_clean_us_max = ds[454];
      s->disp_gpu_blit_count = ds[455];
      s->disp_gpu_blit_us_sum = ds[456];
      s->disp_gpu_blit_us_max = ds[457];
      s->disp_cpu_copy_count = ds[458];
      s->disp_cpu_copy_us_sum = ds[459];
      s->disp_cpu_copy_us_max = ds[460];
      s->disp_touch_to_commit_count = ds[461];
      s->disp_touch_to_commit_us_sum = ds[462];
      s->disp_touch_to_commit_us_max = ds[463];
      s->disp_touch_to_flip_count = ds[464];
      s->disp_touch_to_flip_us_sum = ds[465];
      s->disp_touch_to_flip_us_max = ds[466];
      s->disp_vsync_flip_count = ds[467];
      s->disp_vsync_flip_us_sum = ds[468];
      s->disp_vsync_flip_us_max = ds[469];
      s->disp_budget_us_sum = ds[470];
      s->disp_last_touch_ticks = ds[471];
      s->disp_last_flip_ticks = ds[472];
      for (unsigned i = 0; i < 8u; i++) {
        s->disp_touch_to_flip_hist[i] = ds[473u + i];
        s->disp_touch_to_commit_hist[i] = ds[481u + i];
        s->disp_gpu_blit_hist[i] = ds[489u + i];
        s->disp_clean_hist[i] = ds[497u + i];
      }
    }
  }
#ifdef FOGONA_GPU
  if (fg_gpu_mapped) {
    volatile const unsigned *gp = (volatile const unsigned *)(FG_VA_GPU_HANDOFF + FG_GPU_PERF_OFF);
    if (gp[0] == FG_GPU_PERF_MAGIC) {
      s->gpu_ops = gp[1];
      s->gpu_blit_count = gp[2];
      s->gpu_blit_us_sum = gp[3];
      s->gpu_blit_us_max = gp[4];
      s->gpu_submit_count = gp[5];
      s->gpu_wait_count = gp[6];
      s->gpu_wait_us_sum = gp[7];
      s->gpu_wait_us_max = gp[8];
      s->gpu_irq_count = gp[9];
      s->gpu_yield_count = gp[10];
      s->gpu_faults = gp[11];
      s->gpu_ticks_per_ms = gp[12];
    }
  }
#endif
  for (unsigned c = 0; c < FG_LM_CORES; c++) {
    fg_read_core_load(c, &s->core_runs[c], &s->core_window[c], &s->core_busy[c]);
  }
}

static bool fg_handle_perf_setup(unsigned char bmReq, unsigned char bReq,
                                 unsigned short wVal, unsigned short wIdx, unsigned short wLen) {
  unsigned long long now = vm_counter();
  fg_usb_hot_until = now + fg_perf_hz() / 10ull; /* stay responsive 100 ms after USB activity */
  if (bReq == 0x50) {
    if (bmReq == 0xc0) {
      static struct fg_perf_snapshot snap;
      fg_fill_perf_snapshot(&snap);
      const unsigned char *src = (const unsigned char *)&snap;
      unsigned len = sizeof(snap);
      if (len > wLen) len = wLen;
      if (len > 3520u) len = 3520u;
      for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = src[i];
      fg_ep0_send(len, wLen);
      return true;
    }
    if (bmReq == 0x40 && !wLen) {
      if (wVal == 1u) {
        fg_perf_fast_until = now + 20ull * fg_perf_hz();
        fg_perf_reset_tick = now;
        fg_lm_kicked = 0;
        if (tk_ready && tk_root_kick) tk_signal(tk_root_kick);
      } else if (wVal == 0u) {
        fg_perf_fast_until = 0;
      }
      fg_ep0_state = 2;
      return true;
    }
  }
  if (bReq == 0x53) {
    if (bmReq == 0xc0) {
      unsigned vals[6];
      vals[0] = fg_replay_active;
      vals[1] = fg_replay_idx;
      vals[2] = fg_replay_count;
      vals[3] = fg_replay_max_gap_us;
      vals[4] = fg_replay_last_err_us;
      vals[5] = fg_replay_start_tick
          ? fg_ticks_to_us((fg_replay_active ? now : fg_replay_end_tick) - fg_replay_start_tick)
          : 0u;
      const unsigned char *src = (const unsigned char *)vals;
      unsigned len = sizeof(vals);
      if (len > wLen) len = wLen;
      for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = src[i];
      fg_ep0_send(len, wLen);
      return true;
    }
    if (bmReq == 0x40) {
      if (wVal == 0u && !wLen) {
        fg_replay_active = 0;
        fg_replay_idx = 0;
        fg_replay_count = 0;
        fg_replay_max_gap_us = 0;
        fg_replay_last_err_us = 0;
        fg_ep0_state = 2;
        return true;
      }
      if (wVal == 1u && wLen >= sizeof(struct fg_touch_step) && wLen <= 3520u &&
          (wLen % sizeof(struct fg_touch_step)) == 0u &&
          (unsigned)wIdx + wLen / sizeof(struct fg_touch_step) <= FG_TOUCH_REPLAY_MAX) {
        unsigned space = (wLen + 63u) & ~63u;
        fg_out_req = 0x53u;
        fg_out_len = wLen;
        fg_out_at = wIdx;
        fg_dcache_flush(FG_VA_DMA_EP0 + 256u, FG_VA_DMA_EP0 + 256u + space);
        fg_ep0_state = 5;
        fg_ep0_trb(0, fg_pa_ep0 + 256u, space, 5);
        return true;
      }
      if (wVal == 2u && !wLen) {
        fg_replay_active = 0;
        fg_replay_idx = 0;
        fg_replay_max_gap_us = 0;
        fg_replay_last_err_us = 0;
        fg_perf_fast_until = now + 20ull * fg_perf_hz();
        if (fg_replay_count > 0u) {
          fg_replay_start_tick = now;
          fg_replay_end_tick = now;
          unsigned long long first_dt = fg_us_to_ticks(fg_replay_steps[0].dt_us);
          if (!first_dt) first_dt = 1;
          fg_replay_next_tick = now + first_dt;
          fg_replay_active = 1;
          if (tk_ready && tk_root_kick) tk_signal(tk_root_kick);
        }
        fg_ep0_state = 2;
        return true;
      }
    }
  }
  return false;
}

static bool fg_perf_out_done(void) {
  if (fg_out_req != 0x53u) return false;
  fg_dcache_flush(FG_VA_DMA_EP0 + 256u, FG_VA_DMA_EP0 + 256u + ((fg_out_len + 63u) & ~63u));
  unsigned n = fg_out_len / sizeof(struct fg_touch_step);
  unsigned base = fg_out_at;
  if (base == 0u) {
    fg_replay_active = 0;
    fg_replay_idx = 0;
    fg_replay_count = 0;
  }
  const volatile struct fg_touch_step *src = (const volatile struct fg_touch_step *)fg_ep0_data_buf;
  for (unsigned i = 0; i < n && base + i < FG_TOUCH_REPLAY_MAX; i++) {
    fg_replay_steps[base + i] = src[i];
  }
  if (base + n > fg_replay_count) {
    unsigned end = base + n;
    fg_replay_count = end <= FG_TOUCH_REPLAY_MAX ? end : FG_TOUCH_REPLAY_MAX;
  }
  return true;
}
