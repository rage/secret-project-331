//! How much work an answer's proof of work takes, as pure functions of the counts.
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

/// The per-user answer window the free allowance is counted in.
pub const USER_WINDOW: Duration = Duration::from_secs(10 * 60);
/// The global per-service window surges are measured in.
pub const SURGE_WINDOW: Duration = Duration::from_secs(60);

/// Surge never multiplies the work by more: a few seconds on a slow laptop for the costliest
/// service.
pub const SURGE_MAX_FACTOR: f64 = 8.0;
/// Multiplies the base when Redis cannot count, so an outage does not remove the brake.
pub const REDIS_DOWN_FACTOR: f64 = 8.0;
/// An exam exercise never takes more than this many times its base.
pub const EXAM_MAX_FACTOR: f64 = 2.0;
/// From this slowdown on, clients explain the wait.
pub const STRONG_FACTOR: f64 = 8.0;
/// How many answers a user may store between a challenge's issue and its spend before a cheaper
/// challenge counts as stale; covers honest prefetching.
pub const STALE_USER_COUNT_TOLERANCE: u64 = 5;

/// How many times its issued value the surge factor may reach before a cheaper challenge counts as
/// stale: the global count wobbles under steady load, and every refusal adds requests to a surge.
pub const STALE_SURGE_TOLERANCE: f64 = 1.5;

/// Backups cost a quarter of a cost-1 answer and are counted apart from answers.
pub const BACKUP_COST: f64 = 0.25;
pub const BACKUP_FREE_PER_WINDOW: u64 = 60;

/// Keeps the secret counter, up to 1.5 times the work, inside `u32`.
const MAX_WORK: f64 = (1u64 << 30) as f64;
/// Past this the work is at [`MAX_WORK`] anyway.
const MAX_DOUBLINGS: u64 = 40;

/// What one exercise service's answers are judged by.
#[derive(Debug, Clone, PartialEq)]
pub struct ServicePolicy {
    /// The service's declared submission cost, multiplying the base work so answers that are
    /// expensive to grade cost more proof of work.
    pub cost: f64,
    /// Answers per [`USER_WINDOW`] a user stores before the work starts doubling.
    pub free_answers_per_window: u64,
    /// Answers per [`SURGE_WINDOW`], across all users, before the work rises.
    pub surge_threshold_per_minute: u64,
}

/// A service's policy with the counts Redis had for it.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceLoad {
    pub policy: ServicePolicy,
    /// The user's answers to the service in the current [`USER_WINDOW`].
    pub user_count: u64,
    /// Everyone's answers to the service in the current [`SURGE_WINDOW`].
    pub surge_count: u64,
}

/// What the work is computed from.
#[derive(Debug, Clone, PartialEq)]
pub enum Conditions {
    /// Every service the answer goes to, with its counts.
    Counted(Vec<ServiceLoad>),
    /// Redis could not count; the cost is the highest service cost.
    Uncounted { cost: f64 },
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
    /// The user's count per service, in the order of [`Conditions::Counted`]; empty otherwise.
    pub user_counts: Vec<u64>,
    pub slowdown: Slowdown,
    pub reason: Option<SlowdownReason>,
}

/// What a challenge was signed with, which the stale rule compares against the present.
#[derive(Debug, Clone, PartialEq)]
pub struct IssuedTerms {
    pub work: u32,
    /// Aligned with the present [`Requirement::user_counts`]; 0 for a service missing then.
    pub user_counts: Vec<u64>,
    pub surge_factor_permille: u64,
}

/// `factor` in thousandths, as a challenge signs it.
pub fn permille(factor: f64) -> u64 {
    (factor * 1000.0).round().clamp(0.0, u64::MAX as f64) as u64
}

/// The cost of the costliest service, 1 when there is none.
pub fn highest_cost(costs: impl IntoIterator<Item = f64>) -> f64 {
    costs.into_iter().reduce(f64::max).unwrap_or(1.0)
}

/// 1 within the free allowance, then doubling every quarter-allowance more, without a cap.
pub fn user_factor(count: u64, free: u64) -> f64 {
    if count < free {
        return 1.0;
    }
    let step = (free / 4).max(1);
    let doublings = ((count - free) / step + 1).min(MAX_DOUBLINGS);
    2f64.powi(i32::try_from(doublings).unwrap_or(i32::MAX))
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

/// The work an answer takes under `conditions`. `base_work` is [`BASE_WORK`] or its test-mode
/// counterpart; `is_ramping_disabled` is the kill switch that leaves only the service cost.
pub fn requirement(
    base_work: f64,
    conditions: &Conditions,
    is_exam: bool,
    is_ramping_disabled: bool,
) -> Requirement {
    let (cost, user_factor, surge_factor, user_counts, is_counted) = match conditions {
        Conditions::Free => {
            return Requirement {
                work: 1,
                user_factor: 1.0,
                surge_factor: 1.0,
                user_counts: Vec::new(),
                slowdown: Slowdown::None,
                reason: None,
            };
        }
        Conditions::Uncounted { cost } => {
            let factor = if is_ramping_disabled {
                1.0
            } else {
                REDIS_DOWN_FACTOR
            };
            (*cost, factor, 1.0, Vec::new(), false)
        }
        Conditions::Counted(loads) => {
            let highest_cost = highest_cost(loads.iter().map(|load| load.policy.cost));
            let (user, surge) = if is_ramping_disabled {
                (1.0, 1.0)
            } else {
                (
                    loads
                        .iter()
                        .map(|load| {
                            user_factor(load.user_count, load.policy.free_answers_per_window)
                        })
                        .fold(1.0, f64::max),
                    loads
                        .iter()
                        .map(|load| {
                            surge_factor(load.surge_count, load.policy.surge_threshold_per_minute)
                        })
                        .fold(1.0, f64::max),
                )
            };
            let user_counts = loads.iter().map(|load| load.user_count).collect();
            (highest_cost, user, surge, user_counts, true)
        }
    };
    let service_base = base_work * cost;
    let mut factor = user_factor * surge_factor;
    if is_exam {
        factor = factor.min(EXAM_MAX_FACTOR);
    }
    let work = (service_base * factor).ceil().clamp(1.0, MAX_WORK);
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
    Requirement {
        work: work as u32,
        user_factor,
        surge_factor,
        user_counts,
        slowdown,
        reason,
    }
}

/// Whether a challenge issued on `issued` terms is too cheap to accept `now`: only when the work rose
/// through a surge past [`STALE_SURGE_TOLERANCE`] or through more than
/// [`STALE_USER_COUNT_TOLERANCE`] answers to some service since, so honest prefetching is not
/// punished.
pub fn is_stale(issued: &IssuedTerms, now: &Requirement) -> bool {
    let has_outgrown_tolerance = now.user_counts.iter().enumerate().any(|(i, count)| {
        *count > issued.user_counts.get(i).copied().unwrap_or(0) + STALE_USER_COUNT_TOLERANCE
    });
    let has_surged = permille(now.surge_factor) as f64
        > issued.surge_factor_permille as f64 * STALE_SURGE_TOLERANCE;
    issued.work < now.work && (has_surged || has_outgrown_tolerance)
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
            free_answers_per_window: 20,
            surge_threshold_per_minute: 300,
        }
    }

    fn quizzes() -> ServicePolicy {
        ServicePolicy {
            cost: 0.25,
            free_answers_per_window: 150,
            surge_threshold_per_minute: 3000,
        }
    }

    fn load(policy: ServicePolicy, user_count: u64, surge_count: u64) -> ServiceLoad {
        ServiceLoad {
            policy,
            user_count,
            surge_count,
        }
    }

    fn counted(loads: Vec<ServiceLoad>) -> Requirement {
        requirement(BASE_WORK, &Conditions::Counted(loads), false, false)
    }

    #[test]
    fn the_user_factor_is_one_within_the_allowance_and_then_doubles_per_step() {
        assert_eq!(user_factor(0, 20), 1.0);
        assert_eq!(user_factor(19, 20), 1.0);
        assert_eq!(user_factor(20, 20), 2.0);
        assert_eq!(user_factor(24, 20), 2.0);
        assert_eq!(user_factor(25, 20), 4.0);
        assert_eq!(user_factor(40, 20), 32.0);
    }

    #[test]
    fn the_user_factor_has_no_cap_short_of_the_work_ceiling() {
        assert_eq!(user_factor(1_000_000, 20), 2f64.powi(40));
        let work = counted(vec![load(tmc(), 1_000_000, 0)]).work;
        assert_eq!(f64::from(work), MAX_WORK);
        assert!(counter_range(work).end() > &work);
    }

    #[test]
    fn the_surge_factor_rises_past_the_threshold_and_stops_at_its_cap() {
        assert_eq!(surge_factor(300, 300), 1.0);
        assert_eq!(surge_factor(600, 300), 4.0);
        assert_eq!(surge_factor(30_000, 300), SURGE_MAX_FACTOR);
        assert_eq!(surge_factor(10, 0), 1.0);
    }

    #[test]
    fn an_unloaded_answer_takes_the_base_times_the_service_cost() {
        let unloaded = counted(vec![load(tmc(), 0, 0)]);
        assert_eq!(unloaded.work, 1600);
        assert_eq!(unloaded.slowdown, Slowdown::None);
        assert_eq!(unloaded.reason, None);
        assert_eq!(counted(vec![load(quizzes(), 0, 0)]).work, 100);
    }

    #[test]
    fn user_and_surge_factors_multiply_and_name_the_larger_as_the_reason() {
        let both = counted(vec![load(tmc(), 20, 600)]);
        assert_eq!(both.work, 1600 * 2 * 4);
        assert_eq!(both.slowdown, Slowdown::Strong);
        assert_eq!(both.reason, Some(SlowdownReason::Surge));
        let user = counted(vec![load(tmc(), 25, 0)]);
        assert_eq!(user.slowdown, Slowdown::Mild);
        assert_eq!(user.reason, Some(SlowdownReason::User));
    }

    #[test]
    fn a_slide_of_several_services_takes_the_highest_cost_and_factors() {
        let mixed = counted(vec![load(quizzes(), 200, 0), load(tmc(), 0, 0)]);
        assert_eq!(mixed.work, 1600 * 2u32.pow(2));
        assert_eq!(mixed.user_counts, vec![200, 0]);
    }

    #[test]
    fn an_exam_exercise_is_capped_at_a_low_maximum() {
        let capped = requirement(
            BASE_WORK,
            &Conditions::Counted(vec![load(tmc(), 1000, 30_000)]),
            true,
            false,
        );
        assert_eq!(f64::from(capped.work), 1600.0 * EXAM_MAX_FACTOR);
        let uncounted = requirement_for_uncounted(true);
        assert_eq!(f64::from(uncounted.work), 1600.0 * EXAM_MAX_FACTOR);
    }

    fn requirement_for_uncounted(is_exam: bool) -> Requirement {
        requirement(
            BASE_WORK,
            &Conditions::Uncounted { cost: 4.0 },
            is_exam,
            false,
        )
    }

    #[test]
    fn an_uncountable_answer_takes_the_raised_fixed_difficulty_without_blaming_anyone() {
        let uncounted = requirement_for_uncounted(false);
        assert_eq!(f64::from(uncounted.work), 1600.0 * REDIS_DOWN_FACTOR);
        assert_eq!(uncounted.reason, None);
    }

    #[test]
    fn the_kill_switch_leaves_only_the_service_cost() {
        let counted = requirement(
            BASE_WORK,
            &Conditions::Counted(vec![load(tmc(), 1000, 30_000)]),
            false,
            true,
        );
        assert_eq!(counted.work, 1600);
        let uncounted = requirement(BASE_WORK, &Conditions::Uncounted { cost: 4.0 }, false, true);
        assert_eq!(uncounted.work, 1600);
    }

    #[test]
    fn a_free_answer_takes_a_single_derivation() {
        let free = requirement(BASE_WORK, &Conditions::Free, false, false);
        assert_eq!(free.work, 1);
    }

    fn terms(requirement: &Requirement) -> IssuedTerms {
        IssuedTerms {
            work: requirement.work,
            user_counts: requirement.user_counts.clone(),
            surge_factor_permille: permille(requirement.surge_factor),
        }
    }

    #[test]
    fn honest_prefetching_within_the_tolerance_is_not_stale() {
        let issued = terms(&counted(vec![load(tmc(), 18, 0)]));
        let now = counted(vec![load(tmc(), 18 + STALE_USER_COUNT_TOLERANCE, 0)]);
        assert!(issued.work < now.work);
        assert!(!is_stale(&issued, &now));
    }

    #[test]
    fn a_stockpiled_challenge_is_stale_once_the_user_count_outgrows_the_tolerance() {
        let issued = terms(&counted(vec![load(tmc(), 0, 0)]));
        let now = counted(vec![load(tmc(), 30, 0)]);
        assert!(is_stale(&issued, &now));
    }

    #[test]
    fn growth_in_one_service_is_not_hidden_by_a_larger_count_in_another() {
        let issued = terms(&counted(vec![load(quizzes(), 200, 0), load(tmc(), 0, 0)]));
        let now = counted(vec![load(quizzes(), 200, 0), load(tmc(), 30, 0)]);
        assert!(is_stale(&issued, &now));
    }

    #[test]
    fn an_unchanged_surge_does_not_read_as_a_rise_after_signing() {
        let issued = terms(&counted(vec![load(tmc(), 19, 302)]));
        let now = counted(vec![load(tmc(), 20, 302)]);
        assert!(issued.work < now.work);
        assert!(!is_stale(&issued, &now));
        let surged = counted(vec![load(tmc(), 19, 600)]);
        assert!(is_stale(&issued, &surged));
    }

    #[test]
    fn a_wobbling_surge_count_is_not_stale() {
        let issued = terms(&counted(vec![load(tmc(), 0, 330)]));
        let now = counted(vec![load(tmc(), 0, 345)]);
        assert!(issued.work < now.work);
        assert!(!is_stale(&issued, &now));
    }

    #[test]
    fn a_surge_since_issue_makes_a_cheaper_challenge_stale() {
        let issued = terms(&counted(vec![load(tmc(), 0, 0)]));
        let now = counted(vec![load(tmc(), 0, 600)]);
        assert!(is_stale(&issued, &now));
    }

    #[test]
    fn a_challenge_at_least_as_hard_as_now_is_never_stale() {
        let issued = terms(&counted(vec![load(tmc(), 30, 600)]));
        assert!(!is_stale(&issued, &counted(vec![load(tmc(), 0, 0)])));
    }

    #[test]
    fn the_highest_cost_keeps_costs_below_one() {
        assert_eq!(highest_cost([0.25]), 0.25);
        assert_eq!(highest_cost([0.25, 4.0]), 4.0);
        assert_eq!(highest_cost([]), 1.0);
    }

    #[test]
    fn the_counter_range_averages_the_work() {
        assert_eq!(counter_range(1), 1..=1);
        assert_eq!(counter_range(400), 200..=600);
        assert_eq!(counter_range(u32::MAX), (u32::MAX / 2)..=u32::MAX);
    }
}
