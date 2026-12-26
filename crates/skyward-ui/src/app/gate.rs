//! The recovery lock: OrangeFox's alternative lockscreen, carried into
//! Skyward as a PIN the pages ask for first, set, changed and turned off
//! from the settings.

use super::*;
use crate::gate::{new_salt, Gate};

impl App {
    /// Hold the pages behind the recovery lock where one is set: called by
    /// the runtime right after it puts the settings of earlier starts in,
    /// before the first frame, with the page that would have shown under
    /// the lock.
    pub fn arm_lock(&mut self) {
        if self.state.lock.is_some() && !self.state.locked {
            self.state.locked = true;
            self.state.gate = GateInput { mode: GateMode::Unlock, ..GateInput::default() };
            if self.screen() != Screen::Lock {
                self.push(Screen::Lock);
            }
            self.refresh();
        }
    }

    /// Begin setting a PIN for the lock, or changing the one it has.
    pub(super) fn gate_set(&mut self) {
        let mode = if self.state.lock.is_some() { GateMode::VerifyChange } else { GateMode::New };
        self.state.gate = GateInput { mode, ..GateInput::default() };
        self.open(Screen::GatePin);
    }

    /// Begin turning the lock off, if one is on.
    pub(super) fn gate_remove(&mut self) {
        if self.state.lock.is_none() {
            return;
        }
        self.state.gate = GateInput { mode: GateMode::VerifyOff, ..GateInput::default() };
        self.open(Screen::GatePin);
    }

    /// A key of the PIN keypad went down: a digit up to eight, erasing a
    /// digit, or confirming what was typed.
    pub(super) fn gate_key(&mut self, cap: Cap, now: u64) -> Vec<Effect> {
        let gate = &mut self.state.gate;
        match cap {
            Cap::Char(ch) if ch.is_ascii_digit() => {
                if gate.code.len() < 8 {
                    gate.code.push(ch);
                    gate.error = None;
                }
            }
            Cap::Backspace => {
                if gate.code.pop().is_some() {
                    gate.error = None;
                }
            }
            Cap::Enter => return self.gate_enter(now),
            _ => return Vec::new(),
        }
        self.refresh();
        Vec::new()
    }

    /// Confirm what was typed on the PIN page, as the page's stage asks:
    /// turning the pages loose, checking the current PIN, taking a new one
    /// and then asking for it again.
    fn gate_enter(&mut self, now: u64) -> Vec<Effect> {
        let code = std::mem::take(&mut self.state.gate.code);
        if code.len() < 4 {
            self.state.gate.error = Some(GateError::Short);
            self.refresh();
            return Vec::new();
        }
        match self.state.gate.mode {
            GateMode::Unlock => {
                if self.state.lock.as_ref().is_some_and(|gate| gate.accepts(&code)) {
                    self.state.locked = false;
                    self.state.gate = GateInput::default();
                    while self.stack.len() > 1 && self.screen() == Screen::Lock {
                        self.stack.pop();
                    }
                    self.settle_page();
                    self.refresh();
                } else {
                    self.state.gate.error = Some(GateError::Wrong);
                    self.refresh();
                }
            }
            GateMode::VerifyChange => {
                if self.state.lock.as_ref().is_some_and(|gate| gate.accepts(&code)) {
                    self.state.gate = GateInput { mode: GateMode::New, ..GateInput::default() };
                    self.refresh();
                } else {
                    self.state.gate.error = Some(GateError::Wrong);
                    self.refresh();
                }
            }
            GateMode::VerifyOff => {
                if self.state.lock.as_ref().is_some_and(|gate| gate.accepts(&code)) {
                    self.state.lock = None;
                    self.gate_leave();
                } else {
                    self.state.gate.error = Some(GateError::Wrong);
                    self.refresh();
                }
            }
            GateMode::New => {
                self.state.gate = GateInput { mode: GateMode::Confirm, first: code, ..GateInput::default() };
                self.refresh();
            }
            GateMode::Confirm => {
                if self.state.gate.first == code {
                    let salt = new_salt();
                    self.state.lock = Some(Gate::make(&code, salt));
                    self.gate_leave();
                    let l = self.state.lang;
                    self.say(l.pick(texts::gate::ON), now);
                } else {
                    self.state.gate = GateInput { mode: GateMode::New, error: Some(GateError::Mismatch), ..GateInput::default() };
                    self.refresh();
                }
            }
        }
        Vec::new()
    }

    /// Leave the PIN page for the lock's own settings page, the lock
    /// cleared or made as it stands.
    fn gate_leave(&mut self) {
        self.state.gate = GateInput::default();
        self.leave(true);
        while matches!(self.screen(), Screen::GatePin) {
            self.stack.pop();
        }
        self.settle_page();
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    #[test]
    fn setting_a_pin_takes_two_matching_entries_and_then_locks_the_start() {
        let mut app = App::new(Screen::GateSetup, W, H, PPD);
        app.act(Action::GateSet, 0);
        assert_eq!(app.screen(), Screen::GatePin);
        for ch in "2580".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        assert_eq!(app.state.gate.mode, GateMode::Confirm);
        // A different second entry starts over.
        for ch in "2581".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        assert_eq!(app.state.gate.mode, GateMode::New);
        assert_eq!(app.state.gate.error, Some(GateError::Mismatch));
        assert!(app.state.lock.is_none());
        for ch in "2580".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        for ch in "2580".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        let gate = app.state.lock.clone().expect("the lock is set");
        assert!(gate.accepts("2580"));
        assert!(!gate.hash.contains("2580"));
        assert_eq!(app.screen(), Screen::GateSetup);
    }

    #[test]
    fn a_locked_start_answers_only_its_pin_page_until_the_pin_is_given() {
        let mut app = App::new(Screen::Home, W, H, PPD);
        app.state.lock = Some(crate::gate::Gate::make("2580", "salt".into()));
        app.arm_lock();
        assert_eq!(app.screen(), Screen::Lock);
        assert!(app.state.locked);
        // Back and every other action are held off while locked.
        assert!(app.act(Action::Back, 0).is_empty());
        assert_eq!(app.screen(), Screen::Lock);
        for ch in "2581".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        assert_eq!(app.state.gate.error, Some(GateError::Wrong));
        assert!(app.state.locked);
        for ch in "2580".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        assert!(!app.state.locked);
        assert_eq!(app.screen(), Screen::Home);
        assert_eq!(app.state.gate, GateInput::default());
    }

    #[test]
    fn too_short_a_pin_is_turned_down_before_it_is_ever_hashed() {
        let mut app = App::new(Screen::GateSetup, W, H, PPD);
        app.act(Action::GateSet, 0);
        for ch in "123".chars() {
            app.act(Action::GateKey(Cap::Char(ch)), 0);
        }
        app.act(Action::GateKey(Cap::Enter), 0);
        assert_eq!(app.state.gate.error, Some(GateError::Short));
        assert_eq!(app.state.gate.mode, GateMode::New);
    }
}
