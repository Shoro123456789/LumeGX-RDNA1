//! Small turns go with the hand ("Match small turns" in the `F10` menu, off by default; to try).
//!
//! Camera reprojection ([`crate::latecam`]) turns MVFG's pictures on when they are made, and that is some hundred
//! milliseconds before they are seen. For aiming that is much, and there the turns are small, be they slow or quick: a
//! picture has nearly all that is needed for them. So as each of MVFG's pictures goes to the screen it is turned on once
//! more, by what the mouse did since, in the one draw [`crate::betweens`] has for that: small turns whole, and of larger
//! ones less and less ([`share`]), as a picture ends at its edges. A large turn so starts with the hand, slower, and then
//! goes as it does without this; it never stands and never goes back.
//!
//! What the camera goes round, the player, stands. It needs what the turning rate needs, but its pictures are no more than
//! MVFG's own; while it is on there are none between them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Asked for (`small_turns` in the settings).
static ASKED: AtomicBool = AtomicBool::new(false);

/// Turns it on or off, also while the title runs.
pub fn ask(on: bool) {
    if ASKED.swap(on, Relaxed) != on {
        tracing::info!("small turns go with the hand: {}", if on { "on" } else { "off" });
    }
}

/// Whether it does something: asked for, with the pictures turned on with the mouse and a queue for them.
pub(crate) fn wanted() -> bool {
    ASKED.load(Relaxed) && crate::latecam::wanted() && crate::presentqueue::own().is_some()
}

/// Whether it is asked for at all.
pub(crate) fn asked() -> bool {
    ASKED.load(Relaxed)
}

/// Degrees up to which a picture is turned on by all there is, and the most. (At 6 what stood behind the player was seen twice.)
const WHOLE: f64 = 2.5;
const MOST: f64 = 4.5;

/// The part of a turn of `far` radians that a picture is turned on by.
pub(crate) fn share(far: f64) -> f64 {
    let whole = WHOLE.to_radians();
    if far <= whole {
        return 1.0;
    }
    let more = 0.6f64.to_radians();
    (whole + more * (1.0 + (far - whole) / more).ln()).min(MOST.to_radians()) / far
}

/// Since the last line in the log: pictures turned on, those by all there was, and the degrees there were and were turned.
static SUMS: Mutex<[f64; 4]> = Mutex::new([0.0; 4]);
/// For the panel: by how much, and of how much, degrees; and when.
static NOW: Mutex<Option<(u64, [f64; 2])>> = Mutex::new(None);

/// A picture was turned on by `by` of `far` radians.
pub(crate) fn turned(by: f64, far: f64) {
    let [by, far] = [by, far].map(f64::to_degrees);
    let now = crate::inputage::now();
    let mut last = NOW.lock().unwrap_or_else(|e| e.into_inner());
    // (The most of a moment: a number that goes with each picture cannot be read.)
    let kept = last.filter(|(at, was)| now.saturating_sub(*at) < 700_000 && was[1] > far);
    if kept.is_none() {
        *last = Some((now, [by, far]));
    }
    drop(last);
    if far < 0.02 {
        return;
    }
    let mut sums = SUMS.lock().unwrap_or_else(|e| e.into_inner());
    for (sum, of) in sums.iter_mut().zip([1.0, f64::from(u8::from(by > 0.98 * far)), far, by]) {
        *sum += of;
    }
}

/// By how much and of how much the pictures were turned on in the last moment, degrees.
pub(crate) fn lately() -> Option<[f64; 2]> {
    asked().then(|| {
        let last = *NOW.lock().unwrap_or_else(|e| e.into_inner());
        last.filter(|(at, _)| crate::inputage::now().saturating_sub(*at) < 1_000_000).map_or([0.0; 2], |l| l.1)
    })
}

/// For the log, with [`crate::latecam`]'s line.
pub(crate) fn say() {
    let [n, whole, far, by] = std::mem::take(&mut *SUMS.lock().unwrap_or_else(|e| e.into_inner()));
    if n > 0.0 {
        tracing::info!(
            "small turns: {n:.0} pictures turned on as they were shown, {:.0}% of them by all the mouse had done; {:.2} degrees of {:.2} in the mean",
            100.0 * whole / n,
            by / n,
            far / n
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_turns_are_whole_and_large_ones_neither_stand_nor_go_back() {
        let by = |far: f64| (share(far.to_radians()) * far, far);
        for far in [0.01, 0.5, 1.0, 2.0, 2.5] {
            assert_eq!(by(far).0, far);
        }
        let mut last = 0.0;
        for k in 1..400 {
            let now = by(f64::from(k) * 0.1).0;
            assert!(now >= last - 1e-9 && now - last <= 0.1 + 1e-9 && now <= MOST + 1e-9, "{k}: {last} {now}");
            // (Up to some fifteen degrees it still goes on.)
            assert!(k > 150 || now > last + 0.001, "{k}");
            last = now;
        }
    }
}
