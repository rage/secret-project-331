//! How much work an answer's proof of work takes, and when an answer is refused outright, as pure
//! functions of the counts.
//!
//! Work is counted in key derivations at the fixed [`COST`]: the solver derives one key per counter
//! value up to the secret one. Difficulty scales the counter range, never the cost, because issuing
//! a challenge derives one key at the full cost.

use std::time::Duration;

use exercise_services_api::{Slowdown, SlowdownReason};

/// PBKDF2 iterations per derived key.
pub const COST: u32 = 100;
pub const TEST_MODE_COST: u32 = 1;

/// Expected derivations for a service of cost 1 with nothing slowing it down, 40 000 PBKDF2
/// iterations in all.
pub const BASE_WORK: f64 = 400.0;
pub const TEST_MODE_BASE_WORK: f64 = 2.0;

/// The per-user windows answers are counted in, in the order of [`ServicePolicy::windows`].
pub const WINDOWS: [Duration; 4] = [
    Duration::from_secs(60),
    Duration::from_secs(15 * 60),
    Duration::from_secs(60 * 60),
    Duration::from_secs(24 * 60 * 60),
];
/// The global per-service window surges are measured in.
pub const SURGE_WINDOW: Duration = Duration::from_secs(60);

/// Surge never multiplies the work by more.
pub const SURGE_MAX_FACTOR: f64 = 8.0;
/// Multiplies the base when Redis cannot count, so an outage does not remove the brake.
pub const REDIS_DOWN_FACTOR: f64 = 8.0;
/// An exam exercise never takes more than this many times its base, and is never refused.
pub const EXAM_MAX_FACTOR: f64 = 2.0;
/// From this slowdown on, clients explain the wait.
pub const STRONG_FACTOR: f64 = 8.0;
/// A challenge is stale once the work an answer takes now exceeds its own by more than this:
/// smaller rises let through answers that other tabs sent meanwhile, and a stockpile of cheap
/// challenges gains at most this factor.
pub const STALE_WORK_RATIO: f64 = 4.0;

/// Backups cost a quarter of a cost-1 answer and are counted apart from answers.
pub const BACKUP_COST: f64 = 0.25;

/// Keeps the secret counter, up to 1.5 times the work, inside `u32`.
const MAX_WORK: f64 = (1u64 << 30) as f64;

/// How one window's count of the user's answers raises the work and when it refuses them.
/// `free < full <= refuse_at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRule {
    /// Answers in the window that cost only the base.
    pub free: u64,
    /// The count at which this window alone has raised the work to the service's cap, rising
    /// exponentially from `free`.
    pub full: u64,
    /// The count from which answers are refused until the window has room again.
    pub refuse_at: u64,
    /// How long the answer that brings the count to `refuse_at` locks the service for the user;
    /// zero for no lock.
    pub lock: Duration,
}

impl WindowRule {
    pub const fn new(free: u64, full: u64, refuse_at: u64, lock_seconds: u64) -> Self {
        Self {
            free,
            full,
            refuse_at,
            lock: Duration::from_secs(lock_seconds),
        }
    }

    /// Whether the counts rise in order, as the ramp and refusal need.
    pub fn is_valid(&self) -> bool {
        self.free < self.full && self.full <= self.refuse_at
    }

    /// Whether a window holding `count` answers refuses the next one.
    fn refuses(&self, count: u64) -> bool {
        count >= self.refuse_at
    }
}

/// What one exercise service's answers are judged by.
#[derive(Debug, Clone, PartialEq)]
pub struct ServicePolicy {
    /// The service's declared submission cost, multiplying the base work so answers that are
    /// expensive to grade cost more proof of work.
    pub cost: f64,
    /// The most the user's counts multiply the service's base work by.
    pub cap: f64,
    /// In the order of [`WINDOWS`].
    pub windows: [WindowRule; 4],
    /// Answers per [`SURGE_WINDOW`], across all users, before the work rises; 0 for no surge.
    pub surge_threshold_per_minute: u64,
    /// Challenges a user may hold unspent for the service.
    pub max_unspent_challenges: u64,
}

/// The policy backups are judged by, whichever service they go to.
pub fn backup_policy() -> ServicePolicy {
    ServicePolicy {
        cost: BACKUP_COST,
        cap: 64.0,
        windows: [
            WindowRule::new(8, 16, 32, 0),
            WindowRule::new(100, 200, 400, 0),
            WindowRule::new(300, 600, 1200, 0),
            WindowRule::new(1500, 3000, 6000, 0),
        ],
        surge_threshold_per_minute: 0,
        max_unspent_challenges: 8,
    }
}

/// A service's policy with the counts Redis had for it.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceLoad {
    pub policy: ServicePolicy,
    /// The user's answers to the service in each of [`WINDOWS`].
    pub counts: [u64; 4],
    /// Time left on the user's lock of the service, if it is locked.
    pub lock_left: Option<Duration>,
    /// Everyone's answers to the service in the current [`SURGE_WINDOW`].
    pub surge_count: u64,
}

/// What the work is computed from.
#[derive(Debug, Clone, PartialEq)]
pub enum Conditions {
    /// Every service the answer goes to, with its counts.
    Counted(Vec<ServiceLoad>),
    /// Redis could not count; the costliest service's cost and its cap.
    Uncounted { cost: f64, cap: f64 },
    /// The previous answer failed on the server's side, so this one is on the house.
    Free,
}

/// The work an answer takes, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    /// Expected key derivations.
    pub work: u32,
    pub user_factor: f64,
    pub surge_factor: f64,
    pub slowdown: Slowdown,
    pub reason: Option<SlowdownReason>,
    /// Per service in the order of [`Conditions::Counted`], how long storing this answer locks it;
    /// empty otherwise.
    pub locks: Vec<Duration>,
}

/// Why an answer is refused before any work: some window is at its refusal count or a service is
/// locked.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    /// `(service, window)` indexes, into [`Conditions::Counted`] and [`WINDOWS`], of the windows at
    /// their refusal count.
    pub full_windows: Vec<(usize, usize)>,
    /// The longest lock left among the services.
    pub lock_left: Duration,
}

/// The costliest service's `(cost, cap)`, `(1, 1)` when there is none.
pub fn costliest(policies: impl IntoIterator<Item = (f64, f64)>) -> (f64, f64) {
    policies
        .into_iter()
        .reduce(|a, b| if b.0 > a.0 { b } else { a })
        .unwrap_or((1.0, 1.0))
}

/// `cap` raised to the windows' summed progress from `free` to `full`, at most `cap`: each window
/// alone reaches the cap at its `full` count, and busy windows compound.
pub fn user_factor(counts: &[u64; 4], policy: &ServicePolicy) -> f64 {
    let cap = policy.cap.max(1.0);
    let exponent: f64 = counts
        .iter()
        .zip(&policy.windows)
        .map(|(&count, rule)| {
            (count + 1).saturating_sub(rule.free) as f64
                / rule.full.saturating_sub(rule.free).max(1) as f64
        })
        .sum();
    cap.powf(exponent).min(cap)
}

/// 1 up to the threshold, then the square of how far past it, capped at [`SURGE_MAX_FACTOR`].
pub fn surge_factor(per_minute: u64, threshold: u64) -> f64 {
    if threshold == 0 || per_minute <= threshold {
        return 1.0;
    }
    (per_minute as f64 / threshold as f64)
        .powi(2)
        .min(SURGE_MAX_FACTOR)
}

/// The windows at their refusal count and the longest lock, or `None` when the answer may go on.
fn refusal(loads: &[ServiceLoad]) -> Option<Refusal> {
    let full_windows: Vec<(usize, usize)> = loads
        .iter()
        .enumerate()
        .flat_map(|(service, load)| {
            load.counts
                .iter()
                .zip(&load.policy.windows)
                .enumerate()
                .filter(|(_, (count, rule))| rule.refuses(**count))
                .map(move |(window, _)| (service, window))
        })
        .collect();
    let lock_left = loads
        .iter()
        .filter_map(|load| load.lock_left)
        .max()
        .unwrap_or(Duration::ZERO);
    (!full_windows.is_empty() || !lock_left.is_zero()).then_some(Refusal {
        full_windows,
        lock_left,
    })
}

/// How long storing one more answer locks the service: the longest lock among the windows it
/// brings to their refusal count.
fn lock_after_answer(load: &ServiceLoad) -> Duration {
    load.counts
        .iter()
        .zip(&load.policy.windows)
        .filter(|(count, rule)| rule.refuses(**count + 1))
        .map(|(_, rule)| rule.lock)
        .max()
        .unwrap_or(Duration::ZERO)
}

/// The work an answer takes under `conditions`, or why it is refused. `base_work` is [`BASE_WORK`]
/// or its test-mode counterpart; `is_ramping_disabled` is the kill switch that leaves only the
/// service cost and refuses nothing. Exam exercises are capped at [`EXAM_MAX_FACTOR`] and never
/// refused or locked.
pub fn requirement(
    base_work: f64,
    conditions: &Conditions,
    is_exam: bool,
    is_ramping_disabled: bool,
) -> Result<Requirement, Refusal> {
    let is_braking = !is_ramping_disabled && !is_exam;
    let (cost, cap, user_factor, surge_factor, locks, is_counted) = match conditions {
        Conditions::Free => {
            return Ok(Requirement {
                work: 1,
                user_factor: 1.0,
                surge_factor: 1.0,
                slowdown: Slowdown::None,
                reason: None,
                locks: Vec::new(),
            });
        }
        Conditions::Uncounted { cost, cap } => {
            let factor = if is_ramping_disabled {
                1.0
            } else {
                REDIS_DOWN_FACTOR.min(cap.max(1.0))
            };
            (*cost, *cap, factor, 1.0, Vec::new(), false)
        }
        Conditions::Counted(loads) => {
            if is_braking && let Some(refusal) = refusal(loads) {
                return Err(refusal);
            }
            let (cost, cap) =
                costliest(loads.iter().map(|load| (load.policy.cost, load.policy.cap)));
            let (user, surge) = if is_ramping_disabled {
                (1.0, 1.0)
            } else {
                (
                    loads
                        .iter()
                        .map(|load| user_factor(&load.counts, &load.policy))
                        .fold(1.0, f64::max),
                    loads
                        .iter()
                        .map(|load| {
                            surge_factor(load.surge_count, load.policy.surge_threshold_per_minute)
                        })
                        .fold(1.0, f64::max),
                )
            };
            let locks = loads
                .iter()
                .map(|load| {
                    if is_braking {
                        lock_after_answer(load)
                    } else {
                        Duration::ZERO
                    }
                })
                .collect();
            (cost, cap, user, surge, locks, true)
        }
    };
    let mut factor = (user_factor * surge_factor).min(cap.max(1.0));
    if is_exam {
        factor = factor.min(EXAM_MAX_FACTOR);
    }
    let work = (base_work * cost * factor).ceil().clamp(1.0, MAX_WORK);
    let slowdown = if factor <= 1.0 {
        Slowdown::None
    } else if factor < STRONG_FACTOR {
        Slowdown::Mild
    } else {
        Slowdown::Strong
    };
    let reason = match slowdown {
        Slowdown::None => None,
        _ if !is_counted => None,
        _ if user_factor >= surge_factor => Some(SlowdownReason::User),
        _ => Some(SlowdownReason::Surge),
    };
    Ok(Requirement {
        work: work as u32,
        user_factor,
        surge_factor,
        slowdown,
        reason,
        locks,
    })
}

/// Whether a challenge issued for `issued_work` is too cheap to accept when an answer takes
/// `work` now.
pub fn is_stale(issued_work: u32, work: u32) -> bool {
    f64::from(work) > f64::from(issued_work) * STALE_WORK_RATIO
}

/// The secret counter's range for `work` expected derivations: centered on it, so a solver averages
/// `work` whatever it does.
pub fn counter_range(work: u32) -> std::ops::RangeInclusive<u32> {
    let low = (work / 2).max(1);
    let high = work.saturating_add(work / 2).max(low);
    low..=high
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmc() -> ServicePolicy {
        ServicePolicy {
            cost: 4.0,
            cap: 4096.0,
            windows: [
                WindowRule::new(2, 4, 8, 300),
                WindowRule::new(10, 18, 36, 1800),
                WindowRule::new(30, 50, 100, 7200),
                WindowRule::new(150, 250, 500, 0),
            ],
            surge_threshold_per_minute: 300,
            max_unspent_challenges: 3,
        }
    }

    fn quizzes() -> ServicePolicy {
        ServicePolicy {
            cost: 0.25,
            cap: 8192.0,
            windows: [
                WindowRule::new(30, 50, 100, 300),
                WindowRule::new(120, 200, 400, 1800),
                WindowRule::new(300, 500, 1000, 7200),
                WindowRule::new(1500, 3000, 6000, 0),
            ],
            surge_threshold_per_minute: 3000,
            max_unspent_challenges: 60,
        }
    }

    fn load(policy: ServicePolicy, counts: [u64; 4], surge_count: u64) -> ServiceLoad {
        ServiceLoad {
            policy,
            counts,
            lock_left: None,
            surge_count,
        }
    }

    fn counted(loads: Vec<ServiceLoad>) -> Result<Requirement, Refusal> {
        requirement(BASE_WORK, &Conditions::Counted(loads), false, false)
    }

    fn work(loads: Vec<ServiceLoad>) -> u32 {
        counted(loads).expect("not refused").work
    }

    fn uncounted(cost: f64, cap: f64, is_exam: bool, is_ramping_disabled: bool) -> Requirement {
        requirement(
            BASE_WORK,
            &Conditions::Uncounted { cost, cap },
            is_exam,
            is_ramping_disabled,
        )
        .expect("an uncounted answer is never refused")
    }

    #[test]
    fn the_free_answers_cost_only_the_base() {
        assert_eq!(work(vec![load(tmc(), [0, 0, 0, 0], 0)]), 1600);
        assert_eq!(work(vec![load(tmc(), [1, 9, 29, 149], 0)]), 1600);
        assert_eq!(work(vec![load(quizzes(), [29, 119, 299, 1499], 0)]), 100);
    }

    #[test]
    fn one_window_climbs_exponentially_to_the_cap_at_its_full_count() {
        let tmc = tmc();
        assert_eq!(user_factor(&[2, 0, 0, 0], &tmc), 64.0);
        assert_eq!(user_factor(&[3, 0, 0, 0], &tmc), 4096.0);
        assert_eq!(user_factor(&[6, 0, 0, 0], &tmc), 4096.0);
        let halfway = user_factor(&[0, 13, 0, 0], &tmc);
        assert!((halfway - 64.0).abs() < 1e-9);
    }

    #[test]
    fn busy_windows_compound() {
        let tmc = tmc();
        let both = user_factor(&[2, 13, 0, 0], &tmc);
        assert!((both - 4096.0).abs() < 1e-9);
        assert_eq!(work(vec![load(tmc, [3, 17, 49, 249], 0)]), 1600 * 4096);
    }

    #[test]
    fn a_full_window_refuses_and_names_itself() {
        let refusal = counted(vec![load(tmc(), [8, 8, 8, 8], 0)]).expect_err("refused");
        assert_eq!(refusal.full_windows, vec![(0, 0)]);
        assert_eq!(refusal.lock_left, Duration::ZERO);
        let refusal = counted(vec![
            load(quizzes(), [0, 0, 0, 0], 0),
            load(tmc(), [0, 36, 100, 0], 0),
        ])
        .expect_err("refused");
        assert_eq!(refusal.full_windows, vec![(1, 1), (1, 2)]);
    }

    #[test]
    fn a_locked_service_refuses_until_the_lock_ends() {
        let mut locked = load(tmc(), [0, 0, 0, 0], 0);
        locked.lock_left = Some(Duration::from_secs(90));
        let refusal = counted(vec![locked]).expect_err("refused");
        assert!(refusal.full_windows.is_empty());
        assert_eq!(refusal.lock_left, Duration::from_secs(90));
    }

    #[test]
    fn the_answer_reaching_a_refusal_count_locks_for_its_windows_longest_lock() {
        let last = counted(vec![load(tmc(), [7, 35, 0, 0], 0)]).expect("not refused");
        assert_eq!(last.locks, vec![Duration::from_secs(1800)]);
        let earlier = counted(vec![load(tmc(), [6, 0, 0, 0], 0)]).expect("not refused");
        assert_eq!(earlier.locks, vec![Duration::ZERO]);
        let daily = counted(vec![load(tmc(), [0, 0, 0, 499], 0)]).expect("not refused");
        assert_eq!(daily.locks, vec![Duration::ZERO]);
    }

    #[test]
    fn surge_multiplies_within_the_cap_and_is_named_when_larger() {
        let surge = counted(vec![load(tmc(), [0, 0, 0, 0], 600)]).expect("not refused");
        assert_eq!(surge.work, 1600 * 4);
        assert_eq!(surge.reason, Some(SlowdownReason::Surge));
        let capped = counted(vec![load(tmc(), [3, 0, 0, 0], 30_000)]).expect("not refused");
        assert_eq!(capped.work, 1600 * 4096);
        assert_eq!(capped.slowdown, Slowdown::Strong);
        assert_eq!(capped.reason, Some(SlowdownReason::User));
        assert_eq!(surge_factor(300, 300), 1.0);
        assert_eq!(surge_factor(30_000, 300), SURGE_MAX_FACTOR);
        assert_eq!(surge_factor(10, 0), 1.0);
    }

    #[test]
    fn a_slide_of_several_services_takes_the_costliest_service_and_the_highest_factor() {
        let mixed = counted(vec![
            load(quizzes(), [40, 0, 0, 0], 0),
            load(tmc(), [0, 0, 0, 0], 0),
        ])
        .expect("not refused");
        let quiz_factor = user_factor(&[40, 0, 0, 0], &quizzes());
        assert_eq!(f64::from(mixed.work), (1600.0 * quiz_factor).ceil());
        assert_eq!(mixed.locks.len(), 2);
    }

    #[test]
    fn an_exam_exercise_is_capped_low_and_never_refused_or_locked() {
        let mut locked = load(tmc(), [100, 100, 100, 1000], 30_000);
        locked.lock_left = Some(Duration::from_secs(600));
        let exam = requirement(BASE_WORK, &Conditions::Counted(vec![locked]), true, false)
            .expect("an exam answer is never refused");
        assert_eq!(f64::from(exam.work), 1600.0 * EXAM_MAX_FACTOR);
        assert_eq!(exam.locks, vec![Duration::ZERO]);
        let exam_uncounted = uncounted(4.0, 4096.0, true, false);
        assert_eq!(f64::from(exam_uncounted.work), 1600.0 * EXAM_MAX_FACTOR);
    }

    #[test]
    fn an_uncountable_answer_takes_the_raised_fixed_difficulty_within_its_cap() {
        let tmc = uncounted(4.0, 4096.0, false, false);
        assert_eq!(f64::from(tmc.work), 1600.0 * REDIS_DOWN_FACTOR);
        assert_eq!(tmc.reason, None);
        assert_eq!(uncounted(BACKUP_COST, 4.0, false, false).work, 400);
    }

    #[test]
    fn the_kill_switch_leaves_only_the_service_cost_and_refuses_nothing() {
        let mut locked = load(tmc(), [100, 100, 100, 1000], 30_000);
        locked.lock_left = Some(Duration::from_secs(600));
        let counted = requirement(BASE_WORK, &Conditions::Counted(vec![locked]), false, true)
            .expect("not refused");
        assert_eq!(counted.work, 1600);
        assert_eq!(counted.locks, vec![Duration::ZERO]);
        assert_eq!(uncounted(4.0, 4096.0, false, true).work, 1600);
    }

    #[test]
    fn a_free_answer_takes_a_single_derivation() {
        let free = requirement(BASE_WORK, &Conditions::Free, false, false).expect("not refused");
        assert_eq!(free.work, 1);
    }

    #[test]
    fn a_challenge_is_stale_only_past_the_work_ratio() {
        assert!(!is_stale(1600, 1600 * 4));
        assert!(is_stale(1600, 1600 * 4 + 1));
        assert!(!is_stale(1600 * 64, 1600));
    }

    #[test]
    fn the_test_and_backup_rules_are_valid() {
        for policy in [tmc(), quizzes(), backup_policy()] {
            assert!(policy.windows.iter().all(WindowRule::is_valid));
        }
    }

    #[test]
    fn the_costliest_service_brings_its_cap() {
        assert_eq!(costliest([(0.25, 8192.0)]), (0.25, 8192.0));
        assert_eq!(costliest([(0.25, 8192.0), (4.0, 4096.0)]), (4.0, 4096.0));
        assert_eq!(costliest([]), (1.0, 1.0));
    }

    #[test]
    fn the_counter_range_averages_the_work() {
        assert_eq!(counter_range(1), 1..=1);
        assert_eq!(counter_range(400), 200..=600);
        assert_eq!(counter_range(u32::MAX), (u32::MAX / 2)..=u32::MAX);
    }
}
