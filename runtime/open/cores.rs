//! Which core an app's threads run on, and when the serve loop must step
//! aside for the services. Plain functions (no kernel calls): the host tests
//! below run them (`make test-unit`).
//!
//! Core 0 holds the services and the Open Runtime, core 1 the app in front,
//! and background apps share every core from 2 up. The app in front's other
//! processes (a browser's render and network processes) run on core 1 with
//! it: with four cores or more Storage and Radio leave core 0 for cores 2
//! and 3 (system/supervisor/service_core.h), where an app at their priority
//! waited seconds for its turn, and the handset's second cluster (4-7)
//! stays at its slowest clock. With one or two cores a tier's core
//! folds onto the ones that exist (sys.rs `tcb_schedule`).

/// The most cores the Open Runtime places threads on. The supervisor hands
/// it a SchedControl capability per core up to this many (supervisor.c).
pub const MAX: u32 = 8;

/// The cores of the first cluster: the services', the app in front's and
/// its other processes'.
pub const CLUSTER: u32 = 4;

/// The core for background app `app` when the kernel runs `cores` cores:
/// cores 2 and up in turn, so two background apps share a core only when
/// there are more apps than cores for them. (With four cores this is the
/// earlier rule, 2 or 3 by the app's low bit.)
pub fn background(app: usize, cores: u32) -> u32 {
    background_on(app, cores, BIG_FIRST)
}

/// The Moto G Play's SM6225 starts its four Cortex-A73s first (its loader's
/// head.S: logical cores 1-4; 0 and 5-7 are Cortex-A53s). There this
/// process and the services that wait on it run on the A73 1 and Storage
/// and Radio on the A53s 5 and 6 (system/supervisor/service_core.h); the
/// app in front on the A73 4 (`front`), its other processes on the A73s 2
/// and 3, and background apps on the A53s 5-7. On core 1 alone, Ladybird's
/// browser, renderer, GPU, network and image processes took turns on one
/// core while three A73s idled, and this process answered them from an A53.
pub const BIG_FIRST: bool = cfg!(fogona_board);

/// The app in front's core: 1, or 4 on a big-first CPU with all eight
/// cores (this process has the A73 1 there).
pub fn front(cores: u32) -> u32 {
    front_on(cores, BIG_FIRST)
}
pub fn front_on(cores: u32, big_first: bool) -> u32 {
    if big_first && cores >= 8 { 4 } else { 1 }
}

/// `background` for a CPU that starts its big cores first (`BIG_FIRST`).
pub fn background_on(app: usize, cores: u32, big_first: bool) -> u32 {
    if big_first && cores >= 8 {
        return 5 + app as u32 % 3;
    }
    let spare = cores.clamp(1, MAX).saturating_sub(2);
    if spare == 0 {
        // One or two cores: the tier's nominal core, folded by the caller.
        return 2 + (app as u32 & 1);
    }
    2 + app as u32 % spare
}

/// The core for process `app` of the app in front, other than the one on
/// screen: core 1, with it. Cores 2 and 3 carry Storage and Radio at the
/// same priority (system/supervisor/service_core.h); there a browser's
/// helpers loaded one shared library every 0.3 s, and Ladybird's second
/// process started 16 s after its first; on core 1, 1 s after.
pub fn family(app: usize, cores: u32) -> u32 {
    family_on(app, cores, BIG_FIRST)
}

/// `family` for a CPU that starts its big cores first (`BIG_FIRST`): the
/// two big cores between this process's and the app in front's, in turn.
pub fn family_on(app: usize, cores: u32, big_first: bool) -> u32 {
    if big_first && cores >= 8 {
        return 2 + app as u32 % 2;
    }
    1
}

/// When the serve loop, done at `now` with a pass begun at `began`, looks
/// again for an answer another service works on: `least` from now, or four
/// times as long as the pass took. The loop runs above the services that
/// make the answer. Looking `least` after a pass *began*, a pass longer than
/// that never slept, and each 64 KiB page-in took three times as long.
pub fn look_again(began: u64, now: u64, least: u64) -> u64 {
    now + (4 * now.saturating_sub(began)).clamp(least, LOOK_MOST_NS)
}
const LOOK_MOST_NS: u64 = 4_000_000;

/// How long the serve loop may run without a pause before it lets the
/// services' priority run once (4 ms: half a frame).
pub const RELIEF_NS: u64 = 4_000_000;

/// Whether the serve loop, busy since `busy_since` without sleeping, must
/// step down to the services' priority for a moment at `now`. Only with
/// more than one core: there an app on another core can keep this thread
/// (above the services, on their core) runnable without end; with one core
/// the app must itself be scheduled to call, and the services run then.
pub fn relief_due(cores: u32, busy_since: u64, now: u64) -> bool {
    cores > 1 && busy_since != 0 && now.wrapping_sub(busy_since) >= RELIEF_NS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_apps_never_take_the_services_or_front_core() {
        for cores in 3..=MAX {
            for app in 0..12 {
                let c = background(app, cores);
                assert!((2..cores).contains(&c), "{} cores, app {}: core {}", cores, app, c);
                assert_eq!(family(app, cores), 1, "{} cores, helper {}", cores, app);
            }
        }
    }

    #[test]
    fn eight_cores_keep_the_app_in_fronts_processes_on_core_1() {
        let (mut seen, mut helpers) = ([0u32; 8], [0u32; 8]);
        for app in 0..8 {
            seen[background(app, 8) as usize] += 1;
            helpers[family(app, 8) as usize] += 1;
        }
        assert_eq!(seen, [0, 0, 2, 2, 1, 1, 1, 1]);
        assert_eq!(helpers, [0, 8, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_big_first_cpu_gives_the_app_in_fronts_processes_the_other_big_cores() {
        let (mut seen, mut helpers) = ([0u32; 8], [0u32; 8]);
        for app in 0..12 {
            seen[background_on(app, 8, true) as usize] += 1;
            helpers[family_on(app, 8, true) as usize] += 1;
        }
        // Background apps on the little cores 5-7 (Storage and Radio's too),
        // the app in front on the big core 4 and its other processes on the
        // big cores 2 and 3: never 0 (Power, Audio) or 1 (this process).
        assert_eq!(seen, [0, 0, 0, 0, 0, 4, 4, 4]);
        assert_eq!(helpers, [0, 0, 6, 6, 0, 0, 0, 0]);
        assert_eq!(front_on(8, true), 4);
        // Fewer cores than the layout needs: the earlier placement.
        for app in 0..12 {
            assert_eq!(front_on(4, true), 1);
            assert_eq!(front_on(8, false), 1);
            assert_eq!(family_on(app, 4, true), 1);
            assert_eq!(background_on(app, 4, true), background_on(app, 4, false));
        }
    }

    #[test]
    fn four_cores_keep_the_earlier_placement_for_everyone() {
        for app in 0..12 {
            assert_eq!(background(app, 4), 2 + (app as u32 & 1));
            assert_eq!(family(app, 4), 1);
        }
    }

    #[test]
    fn few_cores_fold_as_before() {
        // tcb_schedule takes the tier's core modulo the cores there are.
        for app in 0..4 {
            assert_eq!(background(app, 1) % 1, 0);
            assert_eq!(background(app, 2) % 2, app as u32 & 1);
        }
        // More cores than MAX are not used.
        assert!(background(7, 64) < MAX);
    }

    #[test]
    fn looking_for_an_answer_leaves_time_to_make_it() {
        let t = 5_000_000_000;
        assert_eq!(look_again(t, t + 20_000, 200_000), t + 220_000, "a quick pass: the least wait");
        assert_eq!(look_again(t, t + 300_000, 200_000), t + 1_500_000, "a slow one: four times its length");
        assert_eq!(look_again(t, t + 90_000_000, 200_000), t + 94_000_000, "never longer than 4 ms");
    }

    #[test]
    fn relief_only_with_more_cores_and_only_after_a_busy_stretch() {
        let t = 1_000_000_000;
        assert!(!relief_due(1, t, t + 10 * RELIEF_NS), "one core never needs it");
        assert!(!relief_due(4, 0, t), "not busy");
        assert!(!relief_due(4, t, t + RELIEF_NS - 1));
        assert!(relief_due(4, t, t + RELIEF_NS));
        assert!(relief_due(8, t, t + 3 * RELIEF_NS));
    }
}
