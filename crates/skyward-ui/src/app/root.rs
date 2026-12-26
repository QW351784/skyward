//! Root solutions and their modules, in the manner of OrangeFox's root
//! and module manager: which of Magisk, KernelSU and APatch is installed,
//! and the modules under `/data/adb/modules`, each with a switch that
//! writes or removes its `disable` file.

use super::*;

impl App {
    /// The runtime answered what root solutions and modules were found, or
    /// why none could be read: the Root page shows it.
    pub fn root_scanned(&mut self, outcome: Result<RootStatus, RootError>, _now: u64) {
        self.state.root = Some(outcome);
        self.refresh();
    }
}

/// A module as its `module.prop` names it and its folder says whether it
/// is enabled, `dir` being that folder's name.
pub fn module_from_prop(dir: &str, prop: &str, enabled: bool) -> RootModule {
    let mut name = String::new();
    let mut version = String::new();
    let mut author = String::new();
    for line in prop.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "name" => name = value.to_string(),
            "version" => version = value.to_string(),
            "author" => author = value.to_string(),
            _ => {}
        }
    }
    if name.is_empty() {
        name = dir.to_string();
    }
    RootModule { dir: dir.to_string(), name, version, author, enabled }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_is_named_by_its_prop_and_falls_back_to_its_folder() {
        let prop = "id=zygisk_lsposed\nname=LSPosed\nversion=v1.9.2 (7024)\nauthor=LSPosed Developers\ndescription=Something\n";
        let m = module_from_prop("zygisk_lsposed", prop, true);
        assert_eq!(m.name, "LSPosed");
        assert_eq!(m.version, "v1.9.2 (7024)");
        assert_eq!(m.author, "LSPosed Developers");
        assert!(m.enabled);
        let bare = module_from_prop("my_module", "id=my_module\n", false);
        assert_eq!(bare.name, "my_module");
        assert!(bare.version.is_empty());
        assert!(!bare.enabled);
    }
}
