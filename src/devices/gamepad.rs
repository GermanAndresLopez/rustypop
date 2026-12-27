//! The battery of a game controller, which Windows tells only to those who ask for controllers. Nothing is sent to it.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use windows::Foundation::EventHandler;
use windows::Gaming::Input::RawGameController;
use windows::core::Result;

/// The battery in percent when exactly one controller is there: with several, nobody could say whose it is.
pub fn battery() -> Option<u8> {
    ask().inspect_err(|e| log::debug!("controllers cannot be asked: {e}")).ok().flatten()
}

fn ask() -> Result<Option<u8>> {
    // The list is empty at first and fills while somebody listens.
    let (to, from) = channel();
    let token = RawGameController::RawGameControllerAdded(&EventHandler::new(move |_, _| {
        let _ = to.send(());
        Ok(())
    }))?;
    let until = Instant::now() + Duration::from_millis(800);
    while from.recv_timeout(until.saturating_duration_since(Instant::now())).is_ok() {}
    let level = level();
    RawGameController::RemoveRawGameControllerAdded(token)?;
    level
}

fn level() -> Result<Option<u8>> {
    let all = RawGameController::RawGameControllers()?;
    if all.Size()? != 1 {
        return Ok(None);
    }
    // One without a battery answers with nothing, which is an error here.
    let Ok(report) = all.GetAt(0)?.TryGetBatteryReport() else { return Ok(None) };
    let of = |v: Result<windows::Foundation::IReference<i32>>| v.and_then(|r| r.Value()).ok();
    Ok(percent(of(report.RemainingCapacityInMilliwattHours()), of(report.FullChargeCapacityInMilliwattHours())))
}

fn percent(left: Option<i32>, full: Option<i32>) -> Option<u8> {
    let (left, full) = (left?, full?);
    (full > 0 && left >= 0).then(|| (left as i64 * 100 / full as i64).min(100) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_reported_stays_unknown() {
        assert_eq!([percent(None, Some(100)), percent(Some(5), Some(0)), percent(Some(700), Some(1000)), percent(Some(9), Some(8))], [None, None, Some(70), Some(100)]);
    }
}
