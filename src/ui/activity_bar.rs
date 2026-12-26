use iced::widget::{column, container, progress_bar, row, text, Space};
use iced::{Alignment, Element, Font, Length};

use crate::theme::engine::{self, ResolvedColors};
use crate::theme::ThemeConfig;

/// Interval between activity-bar ticks.
pub const TICK_MS: u64 = 60;
/// Duration to hold at 99% before jumping to 100%.
pub const FINISHING_HOLD_MS: u64 = 2_000;
/// Duration to display 100% before hiding/resetting the bar.
pub const COMPLETE_HOLD_MS: u64 = 300;

/// Snapshot of the currently running background activity.
#[derive(Debug, Clone)]
pub struct ActivityStatus {
    pub label: String,
    /// Real completion fraction in `0.0..=1.0` when available (downloads).
    pub progress: Option<f32>,
}

/// Discrete stages of the staged activity progress state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityStage {
    Idle,
    RampFast,
    Slow,
    Medium,
    Smooth,
    HoldAt89,
    Finishing,
    FinishingHold,
    Complete,
}

/// Staged progress state machine used by the activity bar.
///
/// While the task is running, progress follows a deliberately unhurried ramp
/// so long operations do not spend most of their time parked at 89%:
/// `0 -> 40` fast, `40 -> 50` slow, checkpoint at 50%, `50 -> 60` medium,
/// checkpoint at 60%, `60 -> 89` smooth, then holds at 89%.
/// When the task completes at any point, it ramps to 99%, holds for 2s,
/// jumps to 100%, displays completion for 300ms, then resets to idle.
#[derive(Debug, Clone)]
pub struct ActivityProgress {
    stage: ActivityStage,
    value: f32,
    elapsed_in_phase_ms: u64,
}

impl Default for ActivityProgress {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivityProgress {
    pub fn new() -> Self {
        Self {
            stage: ActivityStage::Idle,
            value: 0.0,
            elapsed_in_phase_ms: 0,
        }
    }

    #[allow(dead_code)]
    pub fn stage(&self) -> ActivityStage {
        self.stage
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn is_idle(&self) -> bool {
        self.stage == ActivityStage::Idle
    }

    pub fn reset(&mut self) {
        self.stage = ActivityStage::Idle;
        self.value = 0.0;
        self.elapsed_in_phase_ms = 0;
    }

    fn begin_finishing(&mut self) {
        self.stage = ActivityStage::Finishing;
        self.elapsed_in_phase_ms = 0;
    }

    /// Advances the state machine by one 60ms tick.
    pub fn tick(&mut self, task_running: bool) {
        match self.stage {
            ActivityStage::Idle => {
                if task_running {
                    self.stage = ActivityStage::RampFast;
                    self.value = 0.0;
                    self.elapsed_in_phase_ms = 0;
                    self.advance_running();
                }
            }
            ActivityStage::RampFast
            | ActivityStage::Slow
            | ActivityStage::Medium
            | ActivityStage::Smooth
            | ActivityStage::HoldAt89 => {
                if task_running {
                    self.advance_running();
                } else {
                    self.begin_finishing();
                }
            }
            ActivityStage::Finishing => {
                self.value += 5.0;
                if self.value >= 99.0 {
                    self.value = 99.0;
                    self.stage = ActivityStage::FinishingHold;
                    self.elapsed_in_phase_ms = 0;
                }
            }
            ActivityStage::FinishingHold => {
                self.elapsed_in_phase_ms += TICK_MS;
                if self.elapsed_in_phase_ms >= FINISHING_HOLD_MS {
                    self.value = 100.0;
                    self.stage = ActivityStage::Complete;
                    self.elapsed_in_phase_ms = 0;
                }
            }
            ActivityStage::Complete => {
                self.elapsed_in_phase_ms += TICK_MS;
                if self.elapsed_in_phase_ms >= COMPLETE_HOLD_MS {
                    self.reset();
                }
            }
        }
    }

    fn advance_running(&mut self) {
        match self.stage {
            ActivityStage::RampFast => {
                self.value = (self.value + 1.0).min(40.0);
                if self.value >= 40.0 {
                    self.stage = ActivityStage::Slow;
                }
            }
            ActivityStage::Slow => {
                self.value = (self.value + 0.2).min(50.0);
                if self.value >= 50.0 {
                    // Checkpoint at 50%: task is still running, continue medium.
                    self.stage = ActivityStage::Medium;
                }
            }
            ActivityStage::Medium => {
                self.value = (self.value + 0.5).min(60.0);
                if self.value >= 60.0 {
                    // Checkpoint at 60%: task is still running, continue smooth.
                    self.stage = ActivityStage::Smooth;
                }
            }
            ActivityStage::Smooth => {
                self.value = (self.value + 0.25).min(89.0);
                if self.value >= 89.0 {
                    self.stage = ActivityStage::HoldAt89;
                }
            }
            ActivityStage::HoldAt89 => {
                self.value = 89.0;
            }
            _ => {}
        }
    }
}

/// Renders the slim Amber-accented activity progress strip.
pub fn view<'a, M: Clone + 'a>(
    status: ActivityStatus,
    progress: &ActivityProgress,
    theme_cfg: &'a ThemeConfig,
) -> Element<'a, M> {
    let colors = ResolvedColors::from_config(theme_cfg);
    let percent = status
        .progress
        .map(|p| p.clamp(0.0, 1.0) * 100.0)
        .unwrap_or(progress.value())
        .clamp(0.0, 100.0);
    let value = percent / 100.0;

    let label_row = row![
        text(status.label)
            .size(11)
            .font(Font::MONOSPACE)
            .color(colors.accent),
        Space::new().width(Length::Fill),
        text(format!("{percent:.0}%"))
            .size(11)
            .font(Font::MONOSPACE)
            .color(colors.text_muted),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let bar = progress_bar(0.0..=1.0, value)
        .girth(4)
        .length(Length::Fill)
        .style(engine::progress_bar_style(theme_cfg));

    container(column![label_row, bar].spacing(6).width(Length::Fill))
        .width(Length::Fill)
        .padding(iced::Padding {
            top: 10.0,
            right: 24.0,
            bottom: 12.0,
            left: 24.0,
        })
        .style(engine::surface_style(theme_cfg))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick_until_stage(progress: &mut ActivityProgress, target: ActivityStage, max: usize) {
        for _ in 0..max {
            if progress.stage() == target {
                return;
            }
            progress.tick(true);
        }
        assert_eq!(progress.stage(), target);
    }

    #[test]
    fn staged_progress_follows_ramp_checkpoints_and_hold() {
        let mut progress = ActivityProgress::new();

        // 0 -> 40 fast: +1.0 per tick (40 ticks = 2.4s).
        progress.tick(true);
        assert!((progress.value() - 1.0).abs() < 0.01);
        for _ in 1..40 {
            progress.tick(true);
        }
        assert!((progress.value() - 40.0).abs() < 0.01);
        assert_eq!(progress.stage(), ActivityStage::Slow);

        // 40 -> 50 slow: +0.2 per tick; reaches 50 after 50 ticks.
        for _ in 0..50 {
            assert_eq!(progress.stage(), ActivityStage::Slow);
            progress.tick(true);
        }
        assert!((progress.value() - 50.0).abs() < 0.01);
        assert_eq!(progress.stage(), ActivityStage::Medium);

        // 50 -> 60 medium: +0.5 per tick.
        let before = progress.value();
        progress.tick(true);
        assert!((progress.value() - (before + 0.5)).abs() < 0.01);
        tick_until_stage(&mut progress, ActivityStage::Smooth, 30);
        assert!((progress.value() - 60.0).abs() < 0.01);

        // 60 -> 89 smooth: +0.25 per tick, then holds at 89.
        let before = progress.value();
        progress.tick(true);
        assert!((progress.value() - (before + 0.25)).abs() < 0.01);
        tick_until_stage(&mut progress, ActivityStage::HoldAt89, 200);
        assert!((progress.value() - 89.0).abs() < 0.01);
        for _ in 0..20 {
            progress.tick(true);
            assert_eq!(progress.value(), 89.0);
        }
        assert_eq!(progress.stage(), ActivityStage::HoldAt89);
    }

    #[test]
    fn finishing_ramps_to_99_waits_two_seconds_then_completes_and_resets() {
        let mut progress = ActivityProgress::new();
        tick_until_stage(&mut progress, ActivityStage::Medium, 120);
        // Task finishes at the 50% checkpoint.
        progress.tick(false);
        assert_eq!(progress.stage(), ActivityStage::Finishing);

        // Finishing ramps at +5 per tick up to 99.
        let mut finishing_ticks = 0;
        while progress.stage() == ActivityStage::Finishing {
            progress.tick(false);
            finishing_ticks += 1;
        }
        assert!(finishing_ticks > 0);
        assert_eq!(progress.stage(), ActivityStage::FinishingHold);
        assert_eq!(progress.value(), 99.0);

        // Hold at 99% for 2.0 seconds (2000ms) before jumping to 100%.
        let mut hold_ticks = 0;
        while progress.stage() == ActivityStage::FinishingHold {
            progress.tick(false);
            hold_ticks += 1;
        }
        assert_eq!(hold_ticks, 34); // 34 * 60ms = 2040ms >= 2000ms
        assert_eq!(progress.stage(), ActivityStage::Complete);
        assert_eq!(progress.value(), 100.0);

        // Display 100% for ~300ms (5 ticks), then hide/reset.
        for _ in 0..4 {
            progress.tick(false);
            assert_eq!(progress.stage(), ActivityStage::Complete);
            assert_eq!(progress.value(), 100.0);
        }
        progress.tick(false);
        assert_eq!(progress.stage(), ActivityStage::Idle);
        assert_eq!(progress.value(), 0.0);
    }

    #[test]
    fn completion_at_sixty_checkpoint_finishes_and_idle_restarts() {
        let mut progress = ActivityProgress::new();
        tick_until_stage(&mut progress, ActivityStage::Smooth, 200);
        assert!((progress.value() - 60.0).abs() < 0.01);

        progress.tick(false);
        assert_eq!(progress.stage(), ActivityStage::Finishing);

        for _ in 0..200 {
            progress.tick(false);
        }
        assert_eq!(progress.stage(), ActivityStage::Idle);

        // A new task restarts the ramp from zero.
        progress.tick(true);
        assert_eq!(progress.stage(), ActivityStage::RampFast);
        assert!((progress.value() - 1.0).abs() < 0.01);
    }
}
