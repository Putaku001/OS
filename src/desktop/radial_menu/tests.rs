use super::*;

fn contains(items: &[Item], cmd: Command) -> bool {
    items
        .iter()
        .any(|i| i.command == cmd || contains(&i.children, cmd))
}

#[test]
fn file_commands_follow_selection_and_wallpaper_rules() {
    use Command::*;
    let web = vec![PathBuf::from("pagina.html")];
    let items = file_options(&web, false, false, false, false);
    for cmd in [
        Open, Copy, Cut, Rename, Delete, Location, CopyPath, Properties, More,
    ] {
        assert!(contains(&items, cmd));
    }
    for cmd in [SetWallpaper, Paste, RunAs] {
        assert!(!contains(&items, cmd));
    }
    let images = vec![PathBuf::from("foto.JPEG")];
    assert!(contains(
        &file_options(&images, false, false, false, false),
        SetWallpaper
    ));
    let multiple = file_options(
        &[web[0].clone(), images[0].clone()],
        false,
        false,
        false,
        false,
    );
    for cmd in [Properties, Location, RunAs, Rename, SetWallpaper] {
        assert!(!contains(&multiple, cmd));
    }
    assert!(contains(
        &file_options(&[PathBuf::from("folder")], true, false, false, true),
        Paste
    ));
    let shortcut = vec![PathBuf::from("programa.lnk")];
    for member in [true, false] {
        let items = file_options(&shortcut, false, true, member, false);
        assert!(contains(&items, RunAs));
        assert_eq!(contains(&items, Delete), !member);
        assert!(!contains(&items, Cut));
        assert!(!contains(&items, Rename));
    }
}

fn entry(id: u32, verb: &str, children: Vec<ShellEntry>) -> ShellEntry {
    ShellEntry {
        id,
        label: verb.into(),
        verb: verb.into(),
        icon: None,
        children,
    }
}

#[test]
fn shell_cascades_keep_ids_and_omit_duplicate_or_unsafe_edits() {
    let ctx = egui::Context::default();
    let mut menu = Menu {
        anchor: Pos2::ZERO,
        target: Target::Background(PathBuf::new()),
        root: system_options(Default::default(), None, false),
        shell: None,
        loading: true,
        navigation: Default::default(),
    };
    menu.attach_shell_entries(
        &ctx,
        vec![
            entry(
                0,
                "",
                vec![
                    entry(1, "newfolder", vec![]),
                    entry(2, ".txt", vec![]),
                    entry(3, ".docx", vec![]),
                ],
            ),
            entry(0, "", vec![entry(4, "delete", vec![])]),
            entry(
                0,
                "",
                vec![entry(5, "pack", vec![]), entry(6, "cut", vec![])],
            ),
            entry(7, "windows.modernshare", vec![]),
            entry(8, "personalize", vec![]),
        ],
    );
    let children = |cmd| {
        &menu
            .root
            .iter()
            .find(|i| i.command == cmd)
            .unwrap()
            .children
    };
    assert!(!menu.loading);
    let new = children(Command::New);
    assert_eq!(new.len(), 4);
    assert!(contains(new, Command::Shell(3)));
    let apps = children(Command::Apps);
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].children.len(), 1);
    assert!(contains(apps, Command::Shell(5)));
    assert!(!contains(apps, Command::Shell(7)));
    assert!(contains(children(Command::More), Command::Shell(7)));
    for id in [1, 2, 4, 6, 8] {
        assert!(!contains(&menu.root, Command::Shell(id)));
    }
    for i in menu
        .root
        .iter()
        .filter(|i| matches!(i.command, Command::Undo | Command::Paste))
    {
        assert!(!i.enabled);
    }
}

#[test]
fn menu_stays_within_all_four_corners_and_does_not_jump_on_expand() {
    for size in [vec2(1536., 960.), vec2(800., 600.), vec2(250., 200.)] {
        let screen = Rect::from_min_size(pos2(19., 31.), size);
        for half in [true, false] {
            for anchor in [
                screen.left_top(),
                screen.left_bottom(),
                screen.right_top(),
                screen.right_bottom(),
                screen.center(),
            ] {
                let (inner, outer) = interaction::rings(anchor, screen, half, 8, 10);
                assert_eq!(
                    inner.center,
                    interaction::rings(anchor, screen, half, 8, 0).0.center
                );
                assert_eq!(inner.left, half && anchor.x == screen.right());
                for ring in [inner, outer] {
                    for index in 0..ring.count {
                        let pos = ring.pos(index);
                        assert!(screen.shrink(ring.width * 0.5).contains(pos));
                        assert_eq!(ring.hit(pos), Some(index));
                    }
                }
            }
        }
    }
}
