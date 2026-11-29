#pragma once
// Watch words: what each thread on the handset was last doing, kept across
// a SoC reset (AArch64 handset only; diagnostics, never read for a
// decision).
//
// One uncached page of DRAM at WATCH_PA (0x43ffe000, in the window the
// loader stages Radio's firmware into, past the firmware's end): the loader
// keeps it across the staging, copies the previous boot's words to
// WATCH_PREVIOUS and clears the live ones (boot/loader/loader.c), so after
// a watchdog reset Power's `power watch` (runtime/open/powerctl.rs) prints
// where every thread stood when the phone stopped.
//
// The live words are WATCH_SLOTS slots of four words. Slot n is component
// n's (its identity, process_entry's first argument), written by
// runtime/transport.c around every IPC it makes (ipc_call, ipc_receive,
// ipc_try_receive), by the Open Runtime's receive (runtime/open/sel4.c), by
// Touch's loop (services/touch/events.c), and by the supervisor for itself
// in slot 0:
//   word 0: notes made (a progress counter),
//   word 1: kind << 24 | argument (the capability slot called or received
//           on, the badge served, the priority asked for),
//   word 2: the counter in milliseconds when the note was made (since the
//           counter started: the boot's own time),
//   word 3: the message: op << 24 | (key & 0xffff) << 8 | (value & 0xff).
// So a thread stuck in a call shows WATCH_CALL with the callee's slot and an
// old word 2, one spinning between notes shows a word 0 that stopped with
// WATCH_SERVE or WATCH_POLL, and a core that stopped shows every slot's word
// 2 near the same time.
// Slot 2 (no component has it): "WTCH", the supervisor's group generation,
// the time the group was wired, and the timekeeper thread's passes.
// Slot 30: Touch's watchdog kicks: kicks, WATCH_KICK << 24 | gate closed
// (bit 23) | the heartbeat's low 16 bits, the time of the last kick, the
// heartbeat. Slot 31: Radio's steps (radio.rs, bt.rs): WATCH_STEP with the
// step (an HCI opcode, a WMT stage) and its argument.
//
// The page is mapped only into processes the supervisor could map it into
// (supervisor.c watch_map), which then start with WATCH_MAGIC in their
// third argument (x2); transport.c writes nothing without it.
enum {
  WATCH_PA = 0x43ffe000,
  // In every process: in the 2 MiB that holds its IPC buffer (0x200000), so
  // no new page table; above every package and stack.
  WATCH_VA = 0x003ff000,
  // In the supervisor.
  WATCH_ROOT_VA = 0x0bffe000,
  WATCH_SLOTS = 32,
  WATCH_WORDS = 4 * WATCH_SLOTS,
  // The previous boot's words, a byte offset into the page.
  WATCH_PREVIOUS = 0x200,
  WATCH_MAGIC = 0x48435457, // "WTCH"
};
enum {
  WATCH_WAIT = 1,     // blocked in a receive on the slot in the argument
  WATCH_SERVE = 2,    // received from the badge in the argument
  WATCH_CALL = 3,     // in a call on the slot in the argument
  WATCH_BACK = 4,     // that call answered
  WATCH_POLL = 5,     // a non-blocking receive found nothing
  WATCH_PRIORITY = 6, // its own priority set to the argument
  WATCH_HOLD = 7,     // Radio: hold_cpu(argument)
  WATCH_STEP = 8,     // a step of the component's own (slot 31: Radio's)
  WATCH_KICK = 9,     // slot 30: Touch kicked the watchdog
  WATCH_REPLY = 10,   // answered and about to receive again
};
enum { WATCH_HEADER = 2, WATCH_TOUCH = 30, WATCH_RADIO = 31 };
// transport.c (weak, does nothing) or platform/sel4/board/watch.c (the
// AArch64 handset): a note in this thread's slot, or in slot `slot`.
void watch_note(unsigned kind, unsigned arg, unsigned detail);
void watch_slot(unsigned slot, unsigned kind, unsigned arg, unsigned detail);
