//! Maintenance tools kept from modified recoveries: clearing a forgotten
//! lock screen and clearing the battery's statistics.

use super::*;

impl App {
    /// The runtime ran the tool: `Ok(true)` cleared something, `Ok(false)`
    /// found nothing to clear, `Err` why it failed.
    pub fn tool_done(&mut self, outcome: Result<bool, String>, now: u64) {
        let l = self.state.lang;
        match outcome {
            Ok(cleared) => self.say(l.pick(if cleared { texts::tools::DONE } else { texts::tools::NOTHING }), now),
            Err(why) => self.say(&why, now),
        }
        self.refresh();
    }

    /// Slide to run the maintenance tool the page shows, which needs the
    /// data partition open.
    pub(super) fn tool_run(&mut self, now: u64) -> Vec<Effect> {
        let l = self.state.lang;
        if !self.state.data.storage_open() {
            self.say(l.pick(texts::tools::LOCKED), now);
            return Vec::new();
        }
        vec![Effect::RunTool { tool: self.state.tool_chosen }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    #[test]
    fn a_tool_needs_the_data_partition_open_and_a_swipe() {
        let (f, i) = (fonts(), info());
        let mut app = App::new(Screen::ToolDetail, W, H, PPD);
        assert!(app.tool_run(0).is_empty(), "the data partition is not open");
        assert_eq!(toast(&app), Some("请先解密或打开数据分区。"));
        app.state.data = Data::Open;
        app.state.tool_chosen = Tool::BatteryStats;
        assert_eq!(swipe(&mut app, &f, &i, Confirm::Tool), vec![Effect::RunTool { tool: Tool::BatteryStats }]);
        app.state.tool_chosen = Tool::Lockscreen;
        assert_eq!(swipe(&mut app, &f, &i, Confirm::Tool), vec![Effect::RunTool { tool: Tool::Lockscreen }]);
        app.state.tool_chosen = Tool::ClearRoot;
        app.state.confirm = 0.0;
        assert_eq!(swipe(&mut app, &f, &i, Confirm::Tool), vec![Effect::RunTool { tool: Tool::ClearRoot }]);
        app.state.tool_chosen = Tool::CleanJunk;
        app.state.confirm = 0.0;
        assert_eq!(swipe(&mut app, &f, &i, Confirm::Tool), vec![Effect::RunTool { tool: Tool::CleanJunk }]);
    }

    #[test]
    fn the_outcome_says_whether_something_was_cleared() {
        let mut app = App::new(Screen::ToolDetail, W, H, PPD);
        app.tool_done(Ok(true), 100);
        assert_eq!(toast(&app), Some("已清除。"));
        app.tool_done(Ok(false), 100);
        assert_eq!(toast(&app), Some("没有需要清除的内容。"));
        app.tool_done(Err("the data partition is not open".into()), 100);
        assert_eq!(toast(&app), Some("the data partition is not open"));
    }
}
