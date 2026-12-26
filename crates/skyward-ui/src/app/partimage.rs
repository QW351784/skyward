//! Raw backups of the physical partitions under /dev/block/by-name, saved as
//! images in Skyward/partitions on internal storage. Restoring an image is
//! the image install page's work.

use super::*;

impl App {
    /// The physical partitions under by-name, as the runtime read them, or
    /// why it could not.
    pub fn parts_read(&mut self, outcome: Result<Vec<PartImage>, String>) {
        self.state.part_images = Some(outcome);
        if let Some(Ok(parts)) = &self.state.part_images
            && self.state.part_chosen >= parts.len()
        {
            self.state.part_chosen = 0;
        }
        self.refresh();
    }

    /// The image of partition `name` was saved, `Ok` with its bytes, or it
    /// was not and `Err` why.
    pub fn part_backed_up(&mut self, outcome: Result<(String, u64), String>, now: u64) {
        let l = self.state.lang;
        match outcome {
            Ok((_name, _bytes)) => self.say(l.pick(texts::partimg::DONE), now),
            Err(why) => self.say(&why, now),
        }
        self.refresh();
    }

    /// The partition the page of one shows.
    pub(super) fn part_chosen(&self) -> Option<&PartImage> {
        self.state.part_images.as_ref()?.as_ref().ok()?.get(self.state.part_chosen)
    }

    /// Slide to back up the partition the page of one shows, once internal
    /// storage is open.
    pub(super) fn part_backup(&mut self, now: u64) -> Vec<Effect> {
        let l = self.state.lang;
        if !self.state.data.storage_open() {
            self.say(l.pick(texts::partimg::LOCKED), now);
            return Vec::new();
        }
        let Some(part) = self.part_chosen() else {
            self.say(l.pick(texts::partimg::EMPTY), now);
            return Vec::new();
        };
        vec![Effect::BackupPart { name: part.name.clone() }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    fn parts() -> Vec<PartImage> {
        vec![
            PartImage { name: "boot_a".into(), bytes: 96 << 20 },
            PartImage { name: "dtbo_a".into(), bytes: 8 << 20 },
        ]
    }

    #[test]
    fn saving_an_image_needs_open_storage_and_the_chosen_partition() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::PartImage, W, H, PPD);
        app.parts_read(Ok(parts()));
        app.state.part_chosen = 0;
        assert!(app.part_backup(0).is_empty(), "internal storage is not open yet");
        assert_eq!(toast(&app), Some("请先解密或打开数据分区。"));
        app.state.data = Data::Open;
        assert_eq!(swipe(&mut app, &f, &i, Confirm::BackupPart), vec![Effect::BackupPart { name: "boot_a".into() }]);
        app.state.part_chosen = 1;
        assert_eq!(swipe(&mut app, &f, &i, Confirm::BackupPart), vec![Effect::BackupPart { name: "dtbo_a".into() }]);
    }

    #[test]
    fn opening_a_partition_and_hearing_how_the_backup_ended() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::PartImages, W, H, PPD);
        app.parts_read(Ok(parts()));
        assert_eq!(app.frame(&f, &i).hits.iter().filter(|h| matches!(h.action, Action::OpenPart(_))).count(), 2);
        tap(&mut app, &f, &i, Action::OpenPart(1));
        assert_eq!(app.screen(), Screen::PartImage);
        assert_eq!(app.state.part_chosen, 1);
        app.part_backed_up(Ok(("dtbo_a".into(), 8 << 20)), 100);
        assert_eq!(toast(&app), Some("分区镜像已保存到 Skyward/partitions。"));
        app.part_backed_up(Err("no space left".into()), 100);
        assert_eq!(toast(&app), Some("no space left"));
    }
}
