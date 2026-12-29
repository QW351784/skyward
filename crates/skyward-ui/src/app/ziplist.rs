//! The zip archive contents page: the entries an archive holds, from its
//! central directory, before anything is unpacked.

use super::*;

impl App {
    /// The zip archive at `path` was listed, or could not be: its page
    /// opens with the entries, or the page that asked says why not.
    pub fn zip_listed(&mut self, path: String, outcome: Result<skyward_install::ZipListing, String>, now: u64) {
        match outcome {
            Ok(listing) => {
                self.state.zip_path = path;
                self.state.zip_listing = Some(listing);
                self.open(Screen::ZipList);
            }
            Err(why) => self.say(&why, now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    #[test]
    fn listing_a_zip_opens_its_entries_and_a_failure_only_says_why() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::Files, W, H, PPD);
        app.set_files("/sdcard".into(), Ok(vec![entry("pack.zip", FileKind::File)]), LISTED);
        app.state.file = Some(entry("pack.zip", FileKind::File));
        app.stack.push((Screen::FileInfo, 0.0, Focus::Unset));
        let mut entries = vec![
            skyward_install::ZipEntry { name: "hello.txt".into(), size: 13, compressed: 13, dir: false },
            skyward_install::ZipEntry { name: "sub/".into(), size: 0, compressed: 0, dir: true },
        ];
        for k in 0..30u64 {
            entries.push(skyward_install::ZipEntry { name: format!("file_{k}.bin"), size: k, compressed: k, dir: false });
        }
        let listing = skyward_install::ZipListing { total: 600, entries };
        app.zip_listed("/sdcard/pack.zip".into(), Ok(listing), 0);
        assert_eq!(app.screen(), Screen::ZipList);
        let frame = app.frame(&f, &i);
        assert_eq!(&*frame.title, "查看压缩包内容");
        assert!(frame.canvas.h > H, "the long entry list scrolls past the screen");
        assert_eq!(app.key(Key::Back, 1000), Vec::new());
        assert_eq!(app.screen(), Screen::FileInfo, "back to the archive the list came from");
        app.zip_listed("/sdcard/bad.zip".into(), Err("not a zip archive".into()), 2000);
        assert_eq!(app.screen(), Screen::FileInfo);
        assert_eq!(toast(&app), Some("not a zip archive"));
    }
}
