//! The super partition pages: the logical partitions of the slot the phone
//! runs from, and growing one to the largest size super and its group leave
//! for it.

use super::*;

impl App {
    /// The logical partitions of super, as the runtime read them, or why it
    /// could not.
    pub fn super_read(&mut self, outcome: Result<SuperSpace, String>) {
        self.state.super_partitions = Some(outcome);
        if let Some(Ok(space)) = &self.state.super_partitions
            && self.state.super_chosen >= space.partitions.len()
        {
            self.state.super_chosen = 0;
        }
        self.refresh();
    }

    /// The partition has grown, and its filesystem too where it could be
    /// grown in place and the table was read back, or it did not and why.
    pub fn super_grown(&mut self, outcome: Result<SuperGrown, String>, now: u64) {
        let l = self.state.lang;
        match outcome {
            Ok(SuperGrown::Done(space)) => {
                self.state.super_partitions = Some(Ok(space));
                self.say(l.pick(texts::superpart::DONE), now);
            }
            Ok(SuperGrown::Partial { space, why }) => {
                self.state.super_partitions = Some(Ok(space));
                self.say(&format!("{} {why}", l.pick(texts::superpart::PARTIAL)), now);
            }
            Err(why) => self.say(&why, now),
        }
        self.refresh();
    }

    /// The logical partition the page of one shows.
    pub(super) fn super_chosen(&self) -> Option<&SuperPartition> {
        self.state.super_partitions.as_ref()?.as_ref().ok()?.partitions.get(self.state.super_chosen)
    }

    /// Slide to grow the partition the page of one shows, when it has room.
    pub(super) fn super_grow(&mut self, now: u64) -> Vec<Effect> {
        let l = self.state.lang;
        match self.super_chosen() {
            Some(p) if p.growable() => vec![Effect::GrowSuper { name: p.name.clone() }],
            _ => {
                self.say(l.pick(texts::superpart::NO_ROOM), now);
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    fn space() -> SuperSpace {
        SuperSpace {
            slot: 1,
            partitions: vec![
                SuperPartition { name: "system_b".into(), bytes: 2 << 30, room: 4 << 30 },
                SuperPartition { name: "vendor_b".into(), bytes: 1 << 30, room: 1 << 30 },
            ],
        }
    }

    #[test]
    fn opening_a_partition_and_sliding_grows_the_one_with_room() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::SuperPartitions, W, H, PPD);
        app.super_read(Ok(space()));
        assert_eq!(app.frame(&f, &i).hits.iter().filter(|h| matches!(h.action, Action::OpenSuper(_))).count(), 2);
        tap(&mut app, &f, &i, Action::OpenSuper(0));
        assert_eq!(app.screen(), Screen::SuperPartition);
        assert_eq!(app.state.super_chosen, 0);
        assert_eq!(swipe(&mut app, &f, &i, Confirm::SuperResize), vec![Effect::GrowSuper { name: "system_b".into() }]);
    }

    #[test]
    fn a_partition_with_no_room_is_not_grown() {
        let mut app = App::new(Screen::SuperPartition, W, H, PPD);
        app.state.super_partitions = Some(Ok(space()));
        app.state.super_chosen = 1;
        assert!(app.super_grow(0).is_empty());
        assert_eq!(toast(&app), Some("这个分区已经没有可扩容的空间。"));
    }

    #[test]
    fn growing_updates_the_list_and_says_why_a_failure_did_not() {
        let mut app = App::new(Screen::SuperPartition, W, H, PPD);
        let mut grown = space();
        grown.partitions[0].bytes = grown.partitions[0].room;
        app.super_grown(Ok(SuperGrown::Done(grown.clone())), 100);
        assert_eq!(app.state.super_partitions, Some(Ok(grown.clone())));
        assert_eq!(toast(&app), Some("分区和文件系统已扩容。"));
        assert!(app.super_grow(100).is_empty(), "the grown partition has no room left");
        app.super_grown(Ok(SuperGrown::Partial { space: grown, why: "erofs cannot be grown in place".into() }), 100);
        assert_eq!(toast(&app), Some("分区已扩容，但文件系统未能扩容： erofs cannot be grown in place"));
        app.super_grown(Err("super is not there".into()), 100);
        assert_eq!(toast(&app), Some("super is not there"));
    }
}
