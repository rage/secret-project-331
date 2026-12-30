//! Our grade in the study registry's terms. Every pair that reaches a batch has been through
//! [`map_grade`] or [`is_known_grade`].

use crate::credit_registrations::CreditRegistrationErrorCode;

/// The spelling Suotar accepts, and the one we send. Both are accepted on the way in.
pub const PASS_FAIL_GRADE_SCALE_ID: &str = "sis-hyl-hyv";
/// The other spelling of the same scale, which our own legacy pull path sends. Suotar refuses it.
pub const PASS_FAIL_GRADE_SCALE_ID_ALT: &str = "sis-hyv-hyl";
pub const NUMERIC_GRADE_SCALE_ID: &str = "sis-0-5";

pub const PASS_GRADE_ID: &str = "1";
pub const FAIL_GRADE_ID: &str = "0";
pub const MAX_NUMERIC_GRADE: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradeScaleFamily {
    PassFail,
    Numeric,
}

pub fn grade_scale_family(grade_scale_id: &str) -> Option<GradeScaleFamily> {
    match grade_scale_id {
        PASS_FAIL_GRADE_SCALE_ID | PASS_FAIL_GRADE_SCALE_ID_ALT => Some(GradeScaleFamily::PassFail),
        NUMERIC_GRADE_SCALE_ID => Some(GradeScaleFamily::Numeric),
        _ => None,
    }
}

/// Whether two scale ids name the same scale. The pass/fail id has two spellings in circulation, so
/// comparing the strings would call an attainment we ourselves registered a different scale.
pub fn same_grade_scale(left: &str, right: &str) -> bool {
    match (grade_scale_family(left), grade_scale_family(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedGrade {
    pub grade_scale_id: String,
    pub grade_id: String,
}

impl MappedGrade {
    /// The grade two nullable columns hold, or `None` unless both are set.
    pub fn from_columns(grade_scale_id: Option<&str>, grade_id: Option<&str>) -> Option<Self> {
        Some(Self {
            grade_scale_id: grade_scale_id?.to_string(),
            grade_id: grade_id?.to_string(),
        })
    }
}

/// What the completion says and what the chosen enrolment says the scale should be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradeSource<'a> {
    pub passed: bool,
    /// `None` for a pass/fail completion.
    pub grade: Option<i32>,
    /// The scale the chosen enrolment says the registry expects, which Suotar requires verbatim.
    pub enrolment_grade_scale_id: Option<&'a str>,
}

/// Maps a completion into the scale the registry expects, preferring what it told us to a guess.
pub fn map_grade(source: GradeSource<'_>) -> Result<MappedGrade, CreditRegistrationErrorCode> {
    let scale_id = source
        .enrolment_grade_scale_id
        .unwrap_or(if source.grade.is_some() {
            NUMERIC_GRADE_SCALE_ID
        } else {
            PASS_FAIL_GRADE_SCALE_ID
        });
    let family =
        grade_scale_family(scale_id).ok_or(CreditRegistrationErrorCode::NoGradeScaleMapping)?;
    let grade_id = match family {
        GradeScaleFamily::PassFail => if source.passed {
            PASS_GRADE_ID
        } else {
            FAIL_GRADE_ID
        }
        .to_string(),
        GradeScaleFamily::Numeric => {
            // Inventing a number would put a grade the teacher never gave on a transcript.
            let grade = source
                .grade
                .ok_or(CreditRegistrationErrorCode::NoGradeScaleMapping)?;
            if !(0..=MAX_NUMERIC_GRADE).contains(&grade) {
                return Err(CreditRegistrationErrorCode::NoGradeScaleMapping);
            }
            grade.to_string()
        }
    };
    Ok(MappedGrade {
        grade_scale_id: scale_id.to_string(),
        grade_id,
    })
}

/// Whether a frozen pair is one we can send. Checked again before batching, so a pair our mapping
/// does not produce fails on our side rather than as Suotar's `invalidGradeForGradeScale`.
pub fn is_known_grade(grade: &MappedGrade) -> bool {
    let grade_id = grade.grade_id.as_str();
    match grade_scale_family(&grade.grade_scale_id) {
        Some(GradeScaleFamily::PassFail) => grade_id == PASS_GRADE_ID || grade_id == FAIL_GRADE_ID,
        Some(GradeScaleFamily::Numeric) => grade_id
            .parse::<i32>()
            .is_ok_and(|grade| (0..=MAX_NUMERIC_GRADE).contains(&grade)),
        None => false,
    }
}

/// How a grade stands against one the registry already holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradeComparison {
    Better,
    /// Equal, worse, or a pair neither of which we recognise.
    NotBetter,
    /// TODO: nobody has told us how a number ranks against a pass, so the two scales are treated as
    /// unrelated. Ask the study registry, and until then never act on a cross-scale difference.
    NotComparable,
}

/// Whether `candidate` is worth pushing over `registered`, which is the frozen pair of an attempt
/// the registry accepted.
///
/// `NotComparable` is not "unknown, try anyway": submitting on a cross-scale difference would ask
/// the registry to replace a pass with a number, or the other way round, on a guess.
pub fn compare_grades(registered: &MappedGrade, candidate: &MappedGrade) -> GradeComparison {
    if !same_grade_scale(&registered.grade_scale_id, &candidate.grade_scale_id) {
        return GradeComparison::NotComparable;
    }
    let Some(family) = grade_scale_family(&candidate.grade_scale_id) else {
        return GradeComparison::NotComparable;
    };
    match (
        grade_rank(family, &registered.grade_id),
        grade_rank(family, &candidate.grade_id),
    ) {
        (Some(registered), Some(candidate)) if candidate > registered => GradeComparison::Better,
        (Some(_), Some(_)) => GradeComparison::NotBetter,
        _ => GradeComparison::NotComparable,
    }
}

/// Where a grade sits within its own scale. Comparable only against another rank of the same scale.
fn grade_rank(family: GradeScaleFamily, grade_id: &str) -> Option<i32> {
    match family {
        GradeScaleFamily::PassFail => match grade_id {
            PASS_GRADE_ID => Some(1),
            FAIL_GRADE_ID => Some(0),
            _ => None,
        },
        GradeScaleFamily::Numeric => grade_id
            .parse::<i32>()
            .ok()
            .filter(|grade| (0..=MAX_NUMERIC_GRADE).contains(grade)),
    }
}

/// Whether the grade `ours` maps to beats every grade in `held`, which is what Suotar requires of an
/// improvement. `None` is a held credit whose grade is unknown.
///
/// Stricter than Suotar where the two differ: an equal grade never submits (Suotar would let a
/// later date or more credits through), and neither does a grade on a scale that does not rank
/// against a held one, or a held grade that is missing.
pub fn improves_on_all(held: &[Option<MappedGrade>], ours: GradeSource<'_>) -> bool {
    map_grade(ours).is_ok_and(|mapped| {
        held.iter().all(|held| {
            held.as_ref()
                .is_some_and(|held| compare_grades(held, &mapped) == GradeComparison::Better)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(passed: bool, grade: Option<i32>) -> GradeSource<'static> {
        GradeSource {
            passed,
            grade,
            enrolment_grade_scale_id: None,
        }
    }

    #[test]
    fn a_completion_with_no_number_maps_to_the_pass_fail_scale() {
        assert_eq!(
            map_grade(source(true, None)),
            Ok(MappedGrade {
                grade_scale_id: PASS_FAIL_GRADE_SCALE_ID.to_string(),
                grade_id: PASS_GRADE_ID.to_string(),
            })
        );
    }

    #[test]
    fn a_graded_completion_maps_to_the_numeric_scale() {
        assert_eq!(
            map_grade(source(true, Some(4))),
            Ok(MappedGrade {
                grade_scale_id: NUMERIC_GRADE_SCALE_ID.to_string(),
                grade_id: "4".to_string(),
            })
        );
    }

    #[test]
    fn the_enrolment_scale_wins_over_the_guess_and_is_sent_verbatim() {
        let with_enrolment = GradeSource {
            enrolment_grade_scale_id: Some(PASS_FAIL_GRADE_SCALE_ID_ALT),
            ..source(true, Some(4))
        };
        assert_eq!(
            map_grade(with_enrolment).unwrap().grade_scale_id,
            PASS_FAIL_GRADE_SCALE_ID_ALT
        );
        assert_eq!(map_grade(with_enrolment).unwrap().grade_id, PASS_GRADE_ID);
    }

    #[test]
    fn an_unrecognised_scale_fails_before_anything_is_sent() {
        let source = GradeSource {
            enrolment_grade_scale_id: Some("sis-something-else"),
            ..source(true, Some(4))
        };
        assert_eq!(
            map_grade(source),
            Err(CreditRegistrationErrorCode::NoGradeScaleMapping)
        );
    }

    #[test]
    fn a_pass_fail_completion_cannot_be_pushed_into_a_numeric_scale() {
        let source = GradeSource {
            enrolment_grade_scale_id: Some(NUMERIC_GRADE_SCALE_ID),
            ..source(true, None)
        };
        assert_eq!(
            map_grade(source),
            Err(CreditRegistrationErrorCode::NoGradeScaleMapping)
        );
    }

    #[test]
    fn a_number_outside_the_scale_does_not_map() {
        assert_eq!(
            map_grade(source(true, Some(7))),
            Err(CreditRegistrationErrorCode::NoGradeScaleMapping)
        );
    }

    #[test]
    fn both_spellings_of_the_pass_fail_scale_are_the_same_scale() {
        assert!(same_grade_scale(
            PASS_FAIL_GRADE_SCALE_ID,
            PASS_FAIL_GRADE_SCALE_ID_ALT
        ));
        assert!(!same_grade_scale(
            PASS_FAIL_GRADE_SCALE_ID,
            NUMERIC_GRADE_SCALE_ID
        ));
    }

    #[test]
    fn only_pairs_the_registry_knows_pass_the_pre_flight() {
        assert!(is_known_grade(&mapped(PASS_FAIL_GRADE_SCALE_ID, "1")));
        assert!(is_known_grade(&mapped(PASS_FAIL_GRADE_SCALE_ID_ALT, "0")));
        assert!(is_known_grade(&mapped(NUMERIC_GRADE_SCALE_ID, "5")));
        assert!(!is_known_grade(&mapped(NUMERIC_GRADE_SCALE_ID, "6")));
        assert!(!is_known_grade(&mapped(PASS_FAIL_GRADE_SCALE_ID, "3")));
        assert!(!is_known_grade(&mapped("sis-something-else", "1")));
    }

    fn mapped(grade_scale_id: &str, grade_id: &str) -> MappedGrade {
        MappedGrade {
            grade_scale_id: grade_scale_id.to_string(),
            grade_id: grade_id.to_string(),
        }
    }

    #[test]
    fn only_a_higher_grade_on_the_same_scale_is_better() {
        use GradeComparison::*;
        let numeric = |grade: &str| mapped(NUMERIC_GRADE_SCALE_ID, grade);
        assert_eq!(
            compare_grades(&mapped(NUMERIC_GRADE_SCALE_ID, "3"), &numeric("4")),
            Better
        );
        assert_eq!(
            compare_grades(&mapped(NUMERIC_GRADE_SCALE_ID, "4"), &numeric("4")),
            NotBetter
        );
        assert_eq!(
            compare_grades(&mapped(NUMERIC_GRADE_SCALE_ID, "4"), &numeric("3")),
            NotBetter
        );
        assert_eq!(
            compare_grades(
                &mapped(PASS_FAIL_GRADE_SCALE_ID, FAIL_GRADE_ID),
                &mapped(PASS_FAIL_GRADE_SCALE_ID_ALT, PASS_GRADE_ID)
            ),
            Better
        );
        assert_eq!(
            compare_grades(
                &mapped(PASS_FAIL_GRADE_SCALE_ID, PASS_GRADE_ID),
                &mapped(PASS_FAIL_GRADE_SCALE_ID, PASS_GRADE_ID)
            ),
            NotBetter
        );
    }

    #[test]
    fn a_grade_on_another_scale_is_never_an_improvement() {
        use GradeComparison::*;
        assert_eq!(
            compare_grades(
                &mapped(NUMERIC_GRADE_SCALE_ID, "3"),
                &mapped(PASS_FAIL_GRADE_SCALE_ID, PASS_GRADE_ID)
            ),
            NotComparable
        );
        assert_eq!(
            compare_grades(
                &mapped(PASS_FAIL_GRADE_SCALE_ID, PASS_GRADE_ID),
                &mapped(NUMERIC_GRADE_SCALE_ID, "5")
            ),
            NotComparable
        );
        assert_eq!(
            compare_grades(
                &mapped("sis-something-else", "3"),
                &mapped("sis-something-else", "4")
            ),
            NotComparable
        );
    }

    /// A pair the registry would reject is not an improvement either: the comparison must not turn a
    /// typo in the frozen snapshot into a resubmission.
    #[test]
    fn an_unreadable_grade_on_a_known_scale_is_not_comparable() {
        assert_eq!(
            compare_grades(
                &mapped(NUMERIC_GRADE_SCALE_ID, "excellent"),
                &mapped(NUMERIC_GRADE_SCALE_ID, "5")
            ),
            GradeComparison::NotComparable
        );
    }

    #[test]
    fn our_grade_improves_only_on_held_grades_it_beats() {
        let ours = source(true, Some(4));
        assert!(improves_on_all(&[], ours));
        assert!(improves_on_all(
            &[Some(mapped(NUMERIC_GRADE_SCALE_ID, "3"))],
            ours
        ));
        assert!(!improves_on_all(
            &[
                Some(mapped(NUMERIC_GRADE_SCALE_ID, "3")),
                Some(mapped(NUMERIC_GRADE_SCALE_ID, "4"))
            ],
            ours
        ));
        assert!(!improves_on_all(&[None], ours));
    }

    #[test]
    fn everything_the_mapping_produces_passes_the_pre_flight() {
        let mut mapped = vec![map_grade(source(true, None)).unwrap()];
        for grade in 0..=MAX_NUMERIC_GRADE {
            mapped.push(map_grade(source(grade > 0, Some(grade))).unwrap());
        }
        for grade in mapped {
            assert!(is_known_grade(&grade), "{grade:?}");
        }
    }
}
