//! Disposable emulator fixture: a missing required sysroot must fail cleanly and recover.
use violet_native_build::{compile, Language, Request, Tools};
fn main() {
    let mut tools = Tools::installed();
    let good = tools.rust_sysroot.clone();
    tools.rust_sysroot = std::path::PathBuf::from("/apps/native-tools/missing-fixture-sysroot");
    let request = Request {
        language: Language::Rust,
        source: "fn main() {}".into(),
    };
    let failure = compile(&request, &tools).expect_err("missing sysroot must fail");
    assert!(failure.contains("can't find crate for `std`"), "{failure}");
    assert_eq!(std::fs::read_dir(&tools.work).unwrap().count(), 0);
    eprintln!("MISSING-SYSROOT-PASS {failure}");
    tools.rust_sysroot = good;
    let (receipt, elf) = compile(&request, &tools).expect("installed sysroot must recover");
    assert_eq!(receipt.length, elf.len());
    assert_eq!(std::fs::read_dir(&tools.work).unwrap().count(), 0);
    eprintln!(
        "MISSING-SYSROOT-RECOVERY-PASS {} {}",
        receipt.length, receipt.sha256
    );
}
