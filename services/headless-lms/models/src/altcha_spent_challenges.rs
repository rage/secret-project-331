//! Proof-of-work challenges already redeemed, so each solved challenge is accepted only once.

use sha2::{Digest, Sha256};

use crate::prelude::*;

/// What the table stores of a challenge's signature.
pub fn signature_digest(signature: &str) -> Vec<u8> {
    Sha256::digest(signature.as_bytes()).to_vec()
}

/// Marks the challenge with `signature` as redeemed. Returns false when it was redeemed before or
/// `expires_at` has passed by the database clock, so a challenge cannot be spent past its deadline.
///
/// `expires_at` is the challenge's own expiry: the row is only needed until then.
pub async fn try_spend(
    conn: &mut PgConnection,
    signature: &str,
    expires_at: DateTime<Utc>,
) -> ModelResult<bool> {
    // Checked again after the insert: it may have waited on a concurrent spend that rolled back.
    let spent_in_time = sqlx::query_scalar!(
        r#"
INSERT INTO altcha_spent_challenges (signature_digest, expires_at)
SELECT $1::bytea, $2::timestamptz
WHERE $2 > clock_timestamp()
ON CONFLICT (signature_digest) DO NOTHING
RETURNING expires_at > clock_timestamp() AS "in_time!"
"#,
        signature_digest(signature),
        expires_at,
    )
    .fetch_optional(conn)
    .await?;
    Ok(spent_in_time == Some(true))
}

/// Whether the challenge with `signature` has been redeemed. Only [`try_spend`] decides a race.
pub async fn is_spent(conn: &mut PgConnection, signature: &str) -> ModelResult<bool> {
    let spent = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM altcha_spent_challenges
    WHERE signature_digest = $1
  ) AS "spent!"
"#,
        signature_digest(signature),
    )
    .fetch_one(conn)
    .await?;
    Ok(spent)
}

/// Hard-deletes challenges that expired over an hour ago. Returns how many rows went.
///
/// The margin covers clock skew between the database and the servers that check expiry: a row
/// deleted while a server still considers its challenge unexpired would let the solution in again.
pub async fn delete_expired(conn: &mut PgConnection) -> ModelResult<u64> {
    let result = sqlx::query!(
        r#"
DELETE FROM altcha_spent_challenges
WHERE expires_at <= now() - INTERVAL '1 hour'
"#,
    )
    .execute(conn)
    .await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::test_helper::*;

    const HOLD: Duration = Duration::from_millis(1500);

    /// Spends `signature` on `waiting` while `first` holds an uncommitted spend of it, then rolls
    /// `first` back after [`HOLD`]. Returns the waiting spend's outcome.
    async fn spend_behind_a_rolled_back_spend(expires_at: DateTime<Utc>) -> bool {
        let signature = Uuid::new_v4().to_string();
        let mut first_conn = Conn::init().await;
        let mut waiting_conn = Conn::init().await;
        let mut first = first_conn.begin().await;
        let mut waiting = waiting_conn.begin().await;
        assert!(
            try_spend(first.as_mut(), &signature, expires_at)
                .await
                .unwrap()
        );
        let started = Instant::now();
        let (spent, ()) =
            tokio::join!(try_spend(waiting.as_mut(), &signature, expires_at), async {
                tokio::time::sleep(HOLD).await;
                first.rollback().await;
            });
        assert!(started.elapsed() >= HOLD, "the second spend did not wait");
        waiting.rollback().await;
        spent.unwrap()
    }

    #[tokio::test]
    async fn a_spend_behind_a_rolled_back_spend_succeeds() {
        assert!(spend_behind_a_rolled_back_spend(Utc::now() + chrono::Duration::minutes(5)).await);
    }

    #[tokio::test]
    async fn a_spend_behind_a_rolled_back_spend_fails_once_the_challenge_expired() {
        assert!(
            !spend_behind_a_rolled_back_spend(Utc::now() + chrono::Duration::milliseconds(500))
                .await
        );
    }
}
