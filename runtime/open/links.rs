//! Names that stand for others. A system call's path goes through here
//! (syscall.rs `at`): `walk` takes it part by part and follows each link it
//! meets, so what the policy, the Shield and the file system are asked about
//! is where the path leads, never the name of a link to it. Plain code: a
//! host test builds it.
use alloc::string::String;

const ENOENT: i32 = -2;
const ENAMETOOLONG: i32 = -36;
const ELOOP: i32 = -40;
/// Links one path may go through, and the bytes of it, as on Linux.
const MOST: u32 = 40;
const LONGEST: usize = 4096;

/// The absolute path a system call names with `path`, relative to the folder
/// `base` gives, as it stands (`walk` takes it apart). An empty path names
/// nothing, as on Linux: taken as the folder itself, `rm -r ""` would remove
/// all that is in it.
pub fn join(path: &str, base: impl FnOnce() -> Result<String, i32>) -> Result<String, i32> {
    match path.as_bytes().first() {
        None => Err(ENOENT),
        Some(b'/') => Ok(String::from(path)),
        Some(_) => Ok(base()? + "/" + path),
    }
}

/// Where the absolute `path` leads, with no ".", ".." or empty parts. `link`:
/// what the link of that name holds, None for any other name. `whole`: a link
/// that is the last part is followed too (stat, open); lstat, unlink, rename
/// and readlink are about the link itself. (After a slash it is followed all
/// the same.) ".." leads out of the folder a link led to, not of the link's.
pub fn walk(path: &str, whole: bool, mut link: impl FnMut(&str) -> Option<String>) -> Result<String, i32> {
    let mut left = String::from(path);
    let (mut out, mut met) = (String::new(), 0);
    'path: loop {
        let mut at = 0;
        loop {
            let tail = left[at..].trim_start_matches('/');
            let part = tail.split('/').next().unwrap_or("");
            let after = &tail[part.len()..];
            at = left.len() - after.len();
            let before = out.len();
            match part {
                "" => break 'path,
                "." => continue,
                ".." => {
                    out.truncate(out.rfind('/').unwrap_or(0));
                    continue;
                }
                _ => {
                    out.push('/');
                    out.push_str(part);
                }
            }
            if after.is_empty() && !whole {
                break 'path;
            }
            let Some(to) = link(&out) else { continue };
            met += 1;
            if met > MOST {
                return Err(ELOOP);
            }
            if to.len() + after.len() >= LONGEST {
                return Err(ENAMETOOLONG);
            }
            out.truncate(if to.starts_with('/') { 0 } else { before });
            left = to + after;
            continue 'path;
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    Ok(out)
}

/// The links that are always there.
pub const FIXED: [(&str, &str); 4] =
    [("/dev/fd", "/proc/self/fd"), ("/dev/stdin", "/proc/self/fd/0"), ("/dev/stdout", "/proc/self/fd/1"), ("/dev/stderr", "/proc/self/fd/2")];
pub fn fixed(path: &str) -> Option<&'static str> {
    FIXED.iter().find(|l| l.0 == path).map(|l| l.1)
}

/// Which of process `pid`'s own descriptors a path names, as /proc/self/fd/N
/// or under its number. Some(-1): a name in that folder that no descriptor has.
pub fn descriptor(path: &str, pid: u32) -> Option<i32> {
    let (who, rest) = path.strip_prefix("/proc/")?.split_once('/')?;
    let name = rest.strip_prefix("fd/").filter(|_| who == "self" || who.parse() == Ok(pid))?;
    let number = name.bytes().all(|b| b.is_ascii_digit()) && (name == "0" || !name.starts_with('0'));
    Some(name.parse().ok().filter(|_| number).unwrap_or(-1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(path: &str) -> Option<String> {
        let to = match path {
            "/tmp/there" => "/data/app",
            "/tmp/near" => "dir/sub",
            "/tmp/up" => "../data",
            "/tmp/file" => "dir/a",
            "/tmp/loop" => "loop",
            "/tmp/round" => "/tmp/back",
            "/tmp/back" => "round/x",
            "/tmp/slash" => "dir/",
            _ => return fixed(path).map(String::from),
        };
        Some(String::from(to))
    }

    #[test]
    fn an_empty_path_names_nothing() {
        let base = || Ok(String::from("/tmp"));
        assert_eq!(join("", base), Err(ENOENT));
        assert_eq!(join("a", base).as_deref(), Ok("/tmp/a"));
        assert_eq!(join("/a", || Err(-9)).as_deref(), Ok("/a"));
        assert_eq!(join("a", || Err(-9)), Err(-9));
    }

    #[test]
    fn a_path_leads_where_its_links_lead() {
        let to = |p: &str| walk(p, true, links).unwrap();
        assert_eq!(to("/"), "/");
        assert_eq!(to("//a/./b//../c/"), "/a/c");
        assert_eq!(to("/../.."), "/");
        assert_eq!(to("/tmp/there/x"), "/data/app/x");
        assert_eq!(to("/tmp/near/x"), "/tmp/dir/sub/x");
        assert_eq!(to("/tmp/up/x"), "/data/x");
        assert_eq!(to("/tmp/file"), "/tmp/dir/a");
        assert_eq!(to("/tmp/slash/b"), "/tmp/dir/b");
        // ".." is that of the folder it led to.
        assert_eq!(to("/tmp/near/../x"), "/tmp/dir/x");
        assert_eq!(to("/tmp/there/../../x"), "/x");
        assert_eq!(to("/dev/fd/7"), "/proc/self/fd/7");
        assert_eq!(to("/dev/stdin"), "/proc/self/fd/0");
    }

    #[test]
    fn the_last_part_is_the_link_itself_when_asked() {
        let name = |p: &str| walk(p, false, links).unwrap();
        assert_eq!(name("/tmp/file"), "/tmp/file");
        assert_eq!(name("/tmp/near/../near"), "/tmp/dir/near");
        assert_eq!(name("/tmp/there"), "/tmp/there");
        // A slash after it means what it leads to.
        assert_eq!(name("/tmp/there/"), "/data/app");
        assert_eq!(name("/tmp/there/."), "/data/app");
        assert_eq!(name("/dev/stdin"), "/dev/stdin");
    }

    #[test]
    fn links_in_a_ring_end() {
        assert_eq!(walk("/tmp/loop", true, links), Err(ELOOP));
        assert_eq!(walk("/tmp/round/x", true, links), Err(ELOOP));
        assert_eq!(walk("/tmp/loop", false, links).as_deref(), Ok("/tmp/loop"));
        let long = "x/".repeat(LONGEST / 2);
        assert_eq!(walk(&alloc::format!("/tmp/near/{long}"), true, links), Err(ENAMETOOLONG));
    }

    #[test]
    fn only_the_callers_own_descriptors_have_a_name() {
        assert_eq!(descriptor("/proc/self/fd/0", 5), Some(0));
        assert_eq!(descriptor("/proc/5/fd/63", 5), Some(63));
        assert_eq!(descriptor("/proc/6/fd/63", 5), None);
        for wrong in ["", "x", "+5", "05", "-1", "5/x", "99999999999"] {
            assert_eq!(descriptor(&alloc::format!("/proc/self/fd/{wrong}"), 5), Some(-1), "{wrong}");
        }
        assert_eq!(descriptor("/proc/self/fd", 5), None);
        assert_eq!(descriptor("/dev/fd/5", 5), None);
    }
}
