extern crate alloc;
#[path = "../../../../system/sentinel/common.rs"]
mod common;
#[path = "../../../../system/sentinel/decide.rs"]
mod decide;
fn main() {
    let agent = decide::Profile::parse("caps: net system\n", common::Origin::Image);
    assert_eq!(decide::path_rule("agent", &agent, "/data/pysgl3/gates-new", true), Err(-2));
    assert!(!decide::exec_crosses("agent", true, "/apps/native-tools/bin/native-build"));
    let worker = decide::Profile::minimal(common::Origin::Installed);
    assert_eq!(decide::path_rule("native-tools", &worker, "/data/native-tools/build/request/main.rs", true), Ok(()));
    assert!(!decide::exec_crosses("native-tools", false, "/apps/native-tools/bin/rustc"));
    assert_eq!(decide::path_rule("native-tools", &worker, "/data/agent.projects/sample.json", false), Err(-2));
    assert_eq!(decide::path_rule("native-tools", &worker, "/data/notes/saved", false), Err(-2));
    assert_eq!(decide::path_rule("native-tools", &worker, "/apps/native-tools/lib", false), Ok(()));
    println!("Shipped policy confirms worker ownership, private workspace and blocked access to other app data");
}
