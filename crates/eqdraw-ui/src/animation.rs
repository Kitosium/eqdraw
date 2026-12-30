use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use eqdraw_core::model::{ExprId, SliderRange};

const FRAME_TIME: Duration = Duration::from_nanos(1_000_000_000 / 30);
const SECONDS_PER_TRAVERSAL: f64 = 4.0;

#[derive(Clone, Copy, Debug, Default)]
enum Mode {
    #[default]
    Bounce,
    Loop,
    Once,
}

#[derive(Debug)]
struct Motion {
    range: SliderRange,
    phase: f64,
    last: Option<Instant>,
    speed: f64,
    mode: Mode,
}

impl Motion {
    fn fraction(&self) -> f64 {
        match self.mode {
            Mode::Bounce => 1.0 - (self.phase - 1.0).abs(),
            Mode::Loop | Mode::Once => self.phase,
        }
    }

    fn advance(&mut self, now: Instant) -> Option<f64> {
        let elapsed = now.saturating_duration_since(self.last?).as_secs_f64();
        let phase = self.phase + elapsed * self.speed / SECONDS_PER_TRAVERSAL;
        self.phase = match self.mode {
            Mode::Bounce => phase % 2.0,
            Mode::Loop if phase > 1.0 => phase % 1.0,
            Mode::Loop => phase,
            Mode::Once if phase >= 1.0 => {
                self.last = None;
                return Some(self.range.at(1.0));
            }
            Mode::Once => phase,
        };
        self.last = Some(now);
        Some(self.range.at(self.fraction()))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Sliders {
    motions: BTreeMap<ExprId, Motion>,
    pub(crate) preview: BTreeMap<ExprId, f64>,
    next_frame: Option<Instant>,
}

impl Sliders {
    fn motion(&mut self, id: ExprId, range: SliderRange, initial: f64) -> &mut Motion {
        let value = self.preview.get(&id).copied().unwrap_or(initial);
        self.motions.entry(id).or_insert_with(|| Motion {
            range,
            phase: range.fraction(value),
            last: None,
            speed: 1.0,
            mode: Mode::default(),
        })
    }

    pub(crate) fn playing(&self, id: ExprId) -> bool {
        self.motions
            .get(&id)
            .is_some_and(|motion| motion.last.is_some())
    }

    pub(crate) fn toggle(&mut self, id: ExprId, range: SliderRange, initial: f64, now: Instant) {
        let motion = self.motion(id, range, initial);
        if motion.last.take().is_none() {
            if motion.phase == 1.0 && matches!(motion.mode, Mode::Loop | Mode::Once) {
                motion.phase = 0.0;
            }
            motion.last = Some(now);
            let start = range.at(motion.fraction());
            self.preview.insert(id, start);
            self.next_frame.get_or_insert(now + FRAME_TIME);
        } else {
            self.stop_clock_if_paused();
        }
    }

    pub(crate) fn tick(&mut self, now: Instant) -> bool {
        let Some(deadline) = self.next_frame.filter(|&deadline| now >= deadline) else {
            return false;
        };
        let mut changed = false;
        for (&id, motion) in &mut self.motions {
            if let Some(value) = motion.advance(now) {
                let previous = self.preview.insert(id, value);
                changed |= previous.is_none_or(|previous| previous.to_bits() != value.to_bits())
                    || motion.last.is_none();
            }
        }
        let next = deadline + FRAME_TIME;
        self.next_frame = Some(if next > now { next } else { now + FRAME_TIME });
        self.stop_clock_if_paused();
        changed
    }

    pub(crate) fn pause_all(&mut self) {
        for motion in self.motions.values_mut() {
            motion.last = None;
        }
        self.next_frame = None;
    }

    pub(crate) const fn deadline(&self) -> Option<Instant> {
        self.next_frame
    }

    pub(crate) fn set_value(&mut self, id: ExprId, value: f64) {
        self.preview.insert(id, value);
        if let Some(motion) = self.motions.get_mut(&id) {
            motion.phase = motion.range.fraction(value);
            motion.last = None;
        }
        self.stop_clock_if_paused();
    }

    pub(crate) fn change_speed(
        &mut self,
        id: ExprId,
        range: SliderRange,
        initial: f64,
        faster: bool,
        now: Instant,
    ) -> f64 {
        let motion = self.motion(id, range, initial);
        if motion.last.is_some() {
            motion.last = Some(now);
        }
        motion.speed = (motion.speed * if faster { 2.0 } else { 0.5 }).clamp(0.25, 4.0);
        motion.speed
    }

    pub(crate) fn cycle_mode(
        &mut self,
        id: ExprId,
        range: SliderRange,
        initial: f64,
    ) -> &'static str {
        let motion = self.motion(id, range, initial);
        motion.phase = motion.fraction();
        let (mode, name) = match motion.mode {
            Mode::Bounce => (Mode::Loop, "loop"),
            Mode::Loop => (Mode::Once, "once"),
            Mode::Once => (Mode::Bounce, "bounce"),
        };
        motion.mode = mode;
        name
    }

    pub(crate) fn remove(&mut self, id: ExprId) {
        self.motions.remove(&id);
        self.preview.remove(&id);
        self.stop_clock_if_paused();
    }

    fn stop_clock_if_paused(&mut self) {
        if !self.motions.values().any(|motion| motion.last.is_some()) {
            self.next_frame = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::{Duration, Instant, SliderRange, Sliders};

    #[test]
    fn late_frames_follow_elapsed_time_and_bounce() {
        let mut sliders = Sliders::default();
        let range = SliderRange::parse("-2,2,0.1").expect("range");
        let start = Instant::now();
        sliders.toggle(1, range, -2.0, start);
        assert!(!sliders.tick(start));
        assert!(sliders.tick(start + Duration::from_secs(4)));
        assert_eq!(sliders.preview.get(&1), Some(&2.0));
        assert!(sliders.tick(start + Duration::from_secs(6)));
        assert_eq!(sliders.preview.get(&1), Some(&0.0));
        sliders.toggle(1, range, -2.0, start + Duration::from_secs(6));
        assert_eq!(sliders.deadline(), None);
    }

    #[test]
    fn independent_speeds_loop_without_disturbing_the_other_slider() {
        let mut sliders = Sliders::default();
        let range = SliderRange::parse("0,4").expect("range");
        let start = Instant::now();
        sliders.toggle(1, range, 0.0, start);
        sliders.toggle(2, range, 0.0, start);
        sliders.cycle_mode(1, range, 0.0);
        sliders.change_speed(1, range, 0.0, true, start);
        assert!(sliders.tick(start + Duration::from_secs(3)));
        assert_eq!(sliders.preview.get(&1), Some(&2.0));
        assert_eq!(sliders.preview.get(&2), Some(&3.0));
        sliders.remove(1);
        assert!(sliders.deadline().is_some());
        assert!(sliders.playing(2));
    }

    #[test]
    fn once_stops_at_the_maximum_and_can_restart() {
        let mut sliders = Sliders::default();
        let range = SliderRange::parse("-2,2").expect("range");
        let start = Instant::now();
        assert_eq!(sliders.cycle_mode(1, range, -2.0), "loop");
        assert_eq!(sliders.cycle_mode(1, range, -2.0), "once");
        sliders.toggle(1, range, -2.0, start);
        let end = start + Duration::from_secs(5);
        assert!(sliders.tick(end));
        assert_eq!(sliders.preview.get(&1), Some(&2.0));
        assert!(!sliders.playing(1));
        assert_eq!(sliders.deadline(), None);
        sliders.toggle(1, range, 2.0, end);
        assert!(sliders.tick(end + Duration::from_secs(1)));
        assert_eq!(sliders.preview.get(&1), Some(&-1.0));
    }
}
