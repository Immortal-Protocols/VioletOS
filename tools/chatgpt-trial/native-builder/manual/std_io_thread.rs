use std::io::Write;
fn main() {
    let root = std::path::Path::new("/data/stdcheck28");
    std::fs::create_dir_all(root).expect("create data folder");
    let answer = std::thread::spawn(|| 6 * 7)
        .join()
        .expect("join worker thread");
    let draft = root.join("draft");
    let saved = root.join("state");
    let mut f = std::fs::File::create(&draft).expect("create file");
    f.write_all(answer.to_string().as_bytes())
        .expect("write file");
    f.sync_all().expect("sync file");
    drop(f);
    std::fs::rename(&draft, &saved).expect("rename file");
    let actual = std::fs::read_to_string(&saved).expect("read file");
    assert_eq!(actual, "42");
    assert!(std::fs::read_dir(root)
        .expect("list directory")
        .any(|v| v.unwrap().file_name() == "state"));
    println!("STD-FS-THREAD-PASS {actual}");
}
