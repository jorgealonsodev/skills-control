//! B1 (RS-04, RS-05): a configuration file that is a symlink (dotfiles)
//! stays a symlink; the real file is edited and backed up.
mod common;
use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const GS: &str = "~/.gentle-shell/agent/settings.json";
const DOT: &str = "~/dotfiles/gs-settings.json";
const TEXT: &str = "{\n  // mine\n  \"theme\": \"dark\"\n}\n";

fn is_link(h: &Home, rel: &str) -> bool {
    fs::symlink_metadata(h.p(rel)).unwrap().file_type().is_symlink()
}

#[test]
fn symlinked_settings_stay_a_link_on_disable_and_undo() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "s1", "Mine.");
    h.write(DOT, TEXT);
    fs::set_permissions(h.p(DOT), fs::Permissions::from_mode(0o640)).unwrap();
    std::os::unix::fs::symlink(h.p(DOT), h.p(GS)).unwrap();
    let before = tree(h.root());

    let mut e = h.checked(&["gentle-shell"]);
    let r = e.apply(&ids(&["s1"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(is_link(&h, GS), "the config link is still a link");
    assert_eq!(fs::read_link(h.p(GS)).unwrap(), h.p(DOT));
    assert!(h.read(DOT).contains("-~/.gentle-shell/agent/skills/s1"), "the dotfile is updated");
    assert_eq!(mode(&h, DOT), 0o640, "the real file keeps its mode");
    // The backup is a regular copy of the real file, with its mode.
    let bk: Vec<_> = fs::read_dir(h.p("~/.local/share/skills-control/config-backups")).unwrap().flatten().collect();
    assert_eq!(bk.len(), 1);
    let md = fs::symlink_metadata(bk[0].path()).unwrap();
    assert!(md.is_file() && md.permissions().mode() & 0o777 == 0o640);
    assert_eq!(fs::read_to_string(bk[0].path()).unwrap(), TEXT);
    // No temporary file left next to the link or the target.
    assert!(fs::read_dir(h.p("~/dotfiles")).unwrap().count() == 1);

    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(is_link(&h, GS));
    assert_eq!(h.read(DOT), TEXT, "original bytes");
    assert_eq!(tree(h.root()), before);
}

#[test]
fn relative_link_chain_is_followed() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "s1", "Mine.");
    h.write(DOT, TEXT);
    // settings.json -> mid.json -> ../../dotfiles/gs-settings.json (relative)
    std::os::unix::fs::symlink("../../dotfiles/gs-settings.json", h.p("~/.gentle-shell/agent/mid.json")).unwrap();
    std::os::unix::fs::symlink("mid.json", h.p(GS)).unwrap();
    let before = tree(h.root());
    let mut e = h.checked(&["gentle-shell"]);
    assert!(e.apply(&ids(&["s1"]), false).failures.is_empty());
    assert!(is_link(&h, GS) && is_link(&h, "~/.gentle-shell/agent/mid.json"));
    assert!(h.read(DOT).contains("/s1"));
    assert!(e.undo().failures.is_empty());
    assert_eq!(tree(h.root()), before);
}
