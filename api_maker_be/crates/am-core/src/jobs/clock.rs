//! A job on a clock, as the `cron` package runs one (`new CronJob(expression, onTick, null, true, timeZone)`) :
//! it fires at the times of its expression in its zone (`crate::cron`, which gives the times the package gives),
//! the next time counted from the moment it fired. Each firing is a task of its own : a firing which takes longer
//! than the time to the next one does not hold it up, as the package does not wait for its `onTick`. A firing is
//! told the moment it was for : every server which fires the same expression in the same zone is told the same one.

use std::future::Future;
use std::time::Duration;

use crate::cron::{CronTime, Zone};

/// A job which fires until it is stopped, or dropped.
#[derive(Debug)]
pub struct Clock {
    stop: tokio::sync::watch::Sender<bool>,
}

impl Clock {
    /// Starts a job : `expression` in `zone` (the name of a zone of the time zone database, `UTC+5`…; the zone
    /// of the process when empty). `work` is given the moment of the firing, in milliseconds since 1970.
    ///
    /// # Errors
    ///
    /// What `cron` says of an expression it does not take, or `Invalid timezone.` for a zone Luxon does not know.
    pub fn start<F, W>(expression: &str, zone: &str, work: W) -> Result<Self, String>
    where
        W: Fn(i64) -> F + Send + Sync + 'static,
        F: Future<Output = ()> + Send + 'static,
    {
        let time = CronTime::parse(expression)?;
        let zone = if zone.is_empty() {
            Zone::System
        } else {
            Zone::of(zone).ok_or_else(|| "Invalid timezone.".to_owned())?
        };
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let work = std::sync::Arc::new(work);
        // A clock which panics (a moment no next time can be counted from) goes on : a job which fired once and never
        // again says nothing about it.
        crate::background::forever("the clock of a job", move || {
            let (time, mut stopped, work) = (time.clone(), stopped.clone(), std::sync::Arc::clone(&work));
            async move {
                loop {
                    let now = now_millis();
                    let Ok(next) = time.next_from(now, zone, now) else { return };
                    // Asleep until then, unless the job is stopped meanwhile (a timer of Node.js can not wait longer
                    // than 24 days : the package sleeps again then, which comes to the same).
                    loop {
                        let left = next.saturating_sub(now_millis());
                        if left <= 0 {
                            break;
                        }
                        let left = Duration::from_millis(u64::try_from(left).unwrap_or(u64::MAX));
                        tokio::select! {
                            () = tokio::time::sleep(left) => {}
                            changed = stopped.changed() => {
                                if changed.is_err() || *stopped.borrow() {
                                    return;
                                }
                            }
                        }
                    }
                    if *stopped.borrow() {
                        return;
                    }
                    tokio::spawn(work(next));
                }
            }
        });
        Ok(Self { stop })
    }

    /// Stops the job : it does not fire again. A firing which is running goes on.
    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The time of the clock of the machine, in milliseconds.
pub(crate) fn now_millis() -> i64 {
    bson::DateTime::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn a_job_fires_every_second_until_it_is_stopped() {
        let fired = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&fired);
        let moments = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let seen = Arc::clone(&moments);
        let clock = Clock::start("* * * * * *", "UTC", move |moment| {
            let counted = Arc::clone(&counted);
            seen.lock().push(moment);
            async move {
                counted.fetch_add(1, Ordering::SeqCst);
            }
        })
        .expect("a job");
        tokio::time::sleep(Duration::from_millis(2_600)).await;
        clock.stop();
        let seen = fired.load(Ordering::SeqCst);
        assert!((2..=3).contains(&seen), "fired {seen} times");
        // Each firing is told the second it was for : whole seconds, one after the other.
        let told = moments.lock().clone();
        assert!(told.iter().all(|moment| moment % 1000 == 0), "{told:?}");
        assert!(told.windows(2).all(|pair| pair[1] - pair[0] == 1000), "{told:?}");
        tokio::time::sleep(Duration::from_millis(1_200)).await;
        assert_eq!(fired.load(Ordering::SeqCst), seen, "no firing once stopped");
    }

    #[tokio::test]
    async fn what_cron_refuses_is_refused() {
        let nothing = |_| async {};
        assert_eq!(Clock::start("* * *", "", nothing).err().as_deref(), Some("Too few fields"));
        assert_eq!(Clock::start("* * * * * *", "Mars/Olympus", nothing).err().as_deref(), Some("Invalid timezone."));
        assert!(Clock::start("0 * * * * *", "Asia/Kolkata", nothing).is_ok());
    }
}
