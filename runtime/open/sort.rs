//! Sorting the Open Runtime's short lists.

/// `v` in order, by insertion: the Open Runtime's lists that are sorted are a few to a few
/// dozen long (the waits touched in one pass, an app's pipes, the resolver's addresses, the
/// installed apps' sectors), where this is as quick as core's sort, which is 2 KiB of code for
/// every type it sorts (the handset's catalog has a fixed window).
pub fn small<T: Ord>(v: &mut [T]) {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && v[j - 1] > v[j] {
            v.swap(j - 1, j);
            j -= 1;
        }
    }
}
