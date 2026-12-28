/* All worker builds use panic=abort. As in Violet's normal app recipe,
   discard unwinding metadata, including core's unused personality reference. */
SECTIONS {
  /DISCARD/ : {
    *(.eh_frame) *(.eh_frame_hdr) *(.gcc_except_table) *(.gcc_except_table.*)
    *(.data.DW.ref.rust_eh_personality) *(.data.rel.local.DW.ref.rust_eh_personality)
  }
}
INSERT AFTER .text;
