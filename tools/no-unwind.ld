/* (9 Dec) The built-in Rust apps are built with panic = "abort": nothing ever unwinds, so their
   unwind tables are only ballast (a panic prints its message and aborts; only a backtrace asked
   for with RUST_BACKTRACE comes out empty). Left out, every app is some 6 % smaller in the boot
   image (Home 71 KB, Notes 29 KB, gzipped), which the loader's window under the ABL's FDT needs.
   tools/build_initfs.py passes this to the link of every app (cargo_build_env). */
SECTIONS {
  /DISCARD/ : { *(.eh_frame) *(.eh_frame_hdr) *(.gcc_except_table) *(.gcc_except_table.*) }
}
INSERT AFTER .text;
