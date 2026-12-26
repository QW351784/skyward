//! The AVB page: what the current slot's top-level vbmeta image says of
//! dm-verity and AVB verification, and turning either or both off and on.

use super::*;

impl App {
    /// The current slot's AVB flags, as the runtime read them, or why it
    /// could not.
    pub fn avb_read(&mut self, outcome: Result<AvbStatus, String>) {
        self.state.avb = Some(outcome);
        self.refresh();
    }

    /// The runtime tried to change the flags: `Ok` gives the flags read
    /// after the change and whether anything was changed, `Err` why it
    /// failed.
    pub fn avb_changed(&mut self, outcome: Result<(AvbStatus, bool), String>, now: u64) {
        let l = self.state.lang;
        match outcome {
            Ok((status, changed)) => {
                self.state.avb = Some(Ok(status));
                self.say(l.pick(if changed { texts::avb::APPLIED } else { texts::avb::ALREADY }), now);
            }
            Err(why) => self.state.avb = Some(Err(why)),
        }
        self.refresh();
    }

    /// A switch on the AVB page: turn `check` over, once the page has read
    /// its state and the bootloader is not locked.
    pub(super) fn avb_toggle(&mut self, check: AvbCheck, now: u64) -> Vec<Effect> {
        let l = self.state.lang;
        let Some(Ok(status)) = &self.state.avb else { return vec![Effect::ReadAvb] };
        if status.locked == Some(true) {
            self.say(l.pick(texts::avb::LOCKED_NOTE), now);
            return Vec::new();
        }
        let on = match check {
            AvbCheck::Verity => status.verity,
            AvbCheck::Verification => status.verification,
        };
        let want = !on;
        vec![Effect::SetAvb {
            verity: (check == AvbCheck::Verity).then_some(want),
            verification: (check == AvbCheck::Verification).then_some(want),
        }]
    }

    /// The one-tap control that turns both checks to `on`, or turns both
    /// off, when the bootloader is not locked.
    pub(super) fn avb_all(&mut self, on: bool, now: u64) -> Vec<Effect> {
        let l = self.state.lang;
        let Some(Ok(status)) = &self.state.avb else { return vec![Effect::ReadAvb] };
        if status.locked == Some(true) {
            self.say(l.pick(texts::avb::LOCKED_NOTE), now);
            return Vec::new();
        }
        let verity = (status.verity != on).then_some(on);
        let verification = (status.verification != on).then_some(on);
        if verity.is_none() && verification.is_none() {
            self.say(l.pick(texts::avb::ALREADY), now);
            Vec::new()
        } else {
            vec![Effect::SetAvb { verity, verification }]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    fn status(verity: bool, verification: bool, locked: Option<bool>) -> AvbStatus {
        AvbStatus { verity, verification, locked }
    }

    #[test]
    fn the_switches_turn_over_one_check_each_and_need_the_bootloader_unlocked() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Avb, W, H, PPD);
        app.avb_read(Ok(status(true, true, Some(false))));
        assert_eq!(
            tap(&mut app, &f, &i, Action::AvbToggle(AvbCheck::Verity)),
            vec![Effect::SetAvb { verity: Some(false), verification: None }]
        );
        assert_eq!(
            tap(&mut app, &f, &i, Action::AvbToggle(AvbCheck::Verification)),
            vec![Effect::SetAvb { verity: None, verification: Some(false) }]
        );
        app.avb_read(Ok(status(true, true, Some(true))));
        assert!(tap(&mut app, &f, &i, Action::AvbToggle(AvbCheck::Verity)).is_empty(), "a locked bootloader is not changed");
        assert_eq!(toast(&app), Some("引导程序已锁定，请先解锁后再修改 AVB 标志。"));
    }

    #[test]
    fn one_tap_turns_off_or_on_only_what_is_not_already_there() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Avb, W, H, PPD);
        app.avb_read(Ok(status(true, false, Some(false))));
        assert_eq!(
            tap(&mut app, &f, &i, Action::AvbDisableAll),
            vec![Effect::SetAvb { verity: Some(false), verification: None }],
            "verification was off already"
        );
        app.avb_read(Ok(status(false, false, Some(false))));
        assert!(tap(&mut app, &f, &i, Action::AvbDisableAll).is_empty());
        assert_eq!(toast(&app), Some("当前已是所选状态。"));
        app.avb_read(Ok(status(false, false, Some(false))));
        assert_eq!(
            tap(&mut app, &f, &i, Action::AvbEnableAll),
            vec![Effect::SetAvb { verity: Some(true), verification: Some(true) }]
        );
        app.avb_read(Ok(status(true, true, Some(false))));
        assert!(tap(&mut app, &f, &i, Action::AvbEnableAll).is_empty());
        assert_eq!(toast(&app), Some("当前已是所选状态。"));
    }

    #[test]
    fn a_change_shows_the_flags_read_back_and_why_a_failure_happened() {
        let mut app = App::new(Screen::Avb, W, H, PPD);
        app.avb_changed(Ok((status(false, false, Some(false)), true)), 100);
        assert_eq!(app.state.avb, Some(Ok(status(false, false, Some(false)))));
        assert_eq!(toast(&app), Some("已写入 AVB 标志，重启后生效。"));
        app.avb_changed(Ok((status(false, false, Some(false)), false)), 100);
        assert_eq!(toast(&app), Some("当前已是所选状态。"));
        app.avb_changed(Err("no vbmeta here".into()), 100);
        assert_eq!(app.state.avb, Some(Err("no vbmeta here".into())));
    }
}
