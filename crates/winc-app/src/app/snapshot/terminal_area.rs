//! 编辑器终端：移动时保留会话，复用文件标签的拖放和窗格，并可移回面板。

use super::*;
use crate::app::terminal::TermTab;
use crate::app::workspace::panes::TabDrop;
use winc_editor::panes::{Axis, Node};
use winc_keymap::{Action, Lookup};
use winc_pty::protocol::Line;

fn terminal_app(name: &str) -> (App, PathBuf, DocumentId) {
    let dir = sample_folder(name);
    let mut app = app_with(&dir.join("short.rs"), false);
    let file = app.editor.active().unwrap().id;
    app.config.terminal_enabled = Some(true);
    app.terminal.primary.open = true;
    app.terminal.height = crate::app::terminal::DEFAULT_HEIGHT;
    app.relayout();
    let mut tab = TermTab::new(1, app.terminal_size());
    tab.name = "session".into();
    tab.rows[0] = Line {
        text: "retained output".into(),
        ..Line::default()
    };
    app.terminal.tabs.push(tab);
    app.focus = Focus::Terminal;
    paint(&mut app);
    (app, dir, file)
}

#[test]
fn terminal_editor_alt_drag_moves_a_single_live_session_instead_of_duplicating_it() {
    let (mut app, dir, file) = terminal_app("terminal-editor-alt");
    app.move_terminal_to_editor();
    paint(&mut app);
    let terminal = app.editor.active().unwrap().id;
    let source = app.editor.panes.focused;
    app.pointer.modifiers = winit::keyboard::ModifiersState::ALT;
    app.drop_tabs(
        &[terminal],
        terminal,
        TabDrop::Split {
            pane: source,
            axis: Axis::Row,
            before: false,
        },
        true,
    );
    paint(&mut app);
    assert_eq!(
        app.editor
            .tabs()
            .iter()
            .map(|doc| doc.id)
            .collect::<Vec<_>>(),
        [terminal]
    );
    let other = app
        .editor
        .panes
        .others
        .iter()
        .find(|pane| pane.id == source)
        .unwrap();
    assert_eq!(other.tabs, [file]);
    assert_eq!(
        app.terminal
            .all_tabs()
            .map(|tab| tab.id)
            .collect::<Vec<_>>(),
        [1]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn renaming_a_split_terminal_survives_repainting_the_other_pane() {
    let (mut app, dir, _) = terminal_app("terminal-editor-rename");
    app.terminal.tabs.push(TermTab::new(2, app.terminal_size()));
    app.move_terminal_to_editor();
    let left = app.editor.active().unwrap().id;
    app.move_terminal_tab_to_editor(
        2,
        TabDrop::Split {
            pane: app.editor.panes.focused,
            axis: Axis::Row,
            before: false,
        },
    );
    let right = app.editor.active().unwrap().id;
    paint(&mut app);
    let tab = app.hits.tabs[0].tab;
    right_click(&mut app, (tab.x + tab.w / 2.0, tab.y + tab.h / 2.0));
    app.run_menu_command(MenuCommand::RenameTerminal);
    paint(&mut app);
    app.on_ime(winit::event::Ime::Commit("server".into()));
    app.finish_terminal_rename(true);
    let titles = [left, right].map(|id| app.editor.document(id).unwrap().title.as_deref());
    assert_eq!(titles, [Some("session"), Some("server")]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shared_terminal_splits_queue_distinct_sessions_in_nested_workspace_panes() {
    let (mut app, dir, file) = terminal_app("terminal-shared-splits");
    let cwd = dir.join("src").as_os_str().as_encoded_bytes().to_vec();
    app.terminal.tabs[0].cwd = cwd.clone();
    app.terminal.tabs[0].shell = Some("custom-shell".into());
    app.move_terminal_to_editor();
    let original = app.editor.active().unwrap().id;
    let left = app.editor.panes.focused;
    // The foreground terminal group need not belong to the active editor document.
    app.rotate_terminal_group(0);
    assert!(app.run_action(Action::SplitRight));
    let right_doc = app.editor.active().unwrap().id;
    let right = app.editor.panes.focused;
    assert_ne!(right_doc, original);
    assert_ne!(right, left);
    assert!(app.editor.active().unwrap().terminal);
    assert_eq!(app.terminal.want, vec![cwd.clone()]);
    assert_eq!(app.terminal.want_shells, [Some("custom-shell".into())]);
    assert_eq!(app.editor.pane_tabs(left).0, [file, original]);
    assert_eq!(app.editor.pane_tabs(right).0, [right_doc]);

    // Split the pending terminal too: its cwd/shell must survive before the helper is ready.
    assert!(app.run_action(Action::SplitDown));
    let below_doc = app.editor.active().unwrap().id;
    let below = app.editor.panes.focused;
    assert_ne!(below_doc, right_doc);
    assert_ne!(below_doc, original);
    assert_eq!(app.editor.pane_tabs(below).0, [below_doc]);
    assert_eq!(app.editor.pane_tabs(right).0, [right_doc]);
    let right_group = app.editor_terminal_group(right_doc).unwrap();
    let below_group = app.editor_terminal_group(below_doc).unwrap();
    assert_ne!(right_group, below_group);
    for group in [right_group, below_group] {
        assert!(app.terminal.group_tabs(group).is_empty());
        assert_eq!(
            app.terminal.group_shell_start(group),
            Some((cwd.clone(), Some("custom-shell".into())))
        );
    }
    assert_eq!(app.terminal.want, [cwd.clone(), cwd.clone()]);
    assert_eq!(
        app.terminal.want_shells,
        vec![Some("custom-shell".into()); 2]
    );
    assert!(app.terminal.want_into.iter().all(Option::is_none));
    assert_eq!(
        app.editor.panes.tree,
        Node::Split {
            axis: Axis::Row,
            share: 0.5,
            first: Box::new(Node::Pane(left)),
            second: Box::new(Node::Split {
                axis: Axis::Column,
                share: 0.5,
                first: Box::new(Node::Pane(right)),
                second: Box::new(Node::Pane(below)),
            }),
        }
    );
    let sessions: Vec<_> = app.terminal.all_tabs().collect();
    assert_eq!(sessions.len(), 1, "new PTYs are queued, not cloned");
    assert_eq!(sessions[0].id, 1);
    assert!(sessions[0].split.is_none());
    assert_eq!(sessions[0].rows[0].text, "retained output");
    for document in [original, right_doc, below_doc] {
        assert_eq!(
            app.editor
                .panes
                .tree
                .panes()
                .iter()
                .filter(|&&pane| app.editor.pane_tabs(pane).0.contains(&document))
                .count(),
            1
        );
    }
    let saved = app.terminal_session_with_tabs(&[(file, 0)]).unwrap();
    assert_eq!(saved.tabs, vec![dir.join("src"); 3]);
    assert_eq!(saved.groups.len(), 3);
    for (pane, group) in saved.groups.iter().enumerate() {
        assert_eq!(group.tabs, 1);
        assert_eq!(group.editor.unwrap().pane, pane);
    }

    // Closing one pending document cancels only its spawn target and collapses its pane.
    assert!(app.run_action(Action::CloseTab));
    assert!(app.editor.document(below_doc).is_none());
    assert_eq!(app.terminal.want, vec![cwd.clone()]);
    assert!(app.editor.document(right_doc).is_some());
    let saved = app.terminal_session_with_tabs(&[(file, 0)]).unwrap();
    assert_eq!(saved.tabs.len(), 2);
    assert_eq!(saved.groups.len(), 2);
    app.focus_pane(right);
    assert!(app.run_action(Action::CloseTab));
    assert!(app.terminal.want.is_empty());
    assert!(!app.editor.panes.is_split());
    assert_eq!(app.editor.pane_tabs(left).0, [file, original]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn workspace_terminal_layout_shortcuts_survive_application_priority_and_non_prompt_chords() {
    let (mut app, dir, _) = terminal_app("terminal-layout-shortcuts");
    winc_keymap::install(winc_keymap::Preset::VsCode, &winc_keymap::Custom::default());
    app.move_terminal_to_editor();
    app.config.terminal_application_priority = Some(true);
    assert!(!app.terminal_at_prompt());
    let table = winc_keymap::current();
    for action in [
        Action::SplitRight,
        Action::SplitDown,
        Action::NextPane,
        Action::PreviousPane,
    ] {
        let binding = table
            .iter()
            .find(|binding| binding.action == action)
            .unwrap();
        if let Some(second) = binding.second {
            assert!(matches!(
                app.lookup_shortcut(binding.first, None),
                Lookup::Chord
            ));
            assert!(matches!(
                app.lookup_shortcut(second, Some(binding.first)),
                Lookup::Run(actions) if actions.contains(&action)
            ));
        } else {
            assert!(matches!(
                app.lookup_shortcut(binding.first, None),
                Lookup::Run(actions) if actions.contains(&action)
            ));
        }
    }
    // 上下切分是单键：直接执行，无需等待组合键第二段。
    let down = table
        .iter()
        .find(|binding| binding.action == Action::SplitDown)
        .unwrap();
    assert!(down.second.is_none());
    assert!(app.on_shortcut(down.first));
    assert!(app.pending_stroke().is_none());
    assert!(matches!(
        app.editor.panes.tree,
        Node::Split {
            axis: Axis::Column,
            ..
        }
    ));

    // 窗格导航仍是组合键：第一段等待，无关第二段不吞，Escape 取消。
    let next = table
        .iter()
        .find(|binding| binding.action == Action::NextPane)
        .unwrap();
    let unrelated = winc_keymap::parse_spec("ctrl+alt+shift+f24").unwrap().0;
    assert!(app.on_shortcut(next.first));
    assert_eq!(app.pending_stroke(), Some(next.first));
    assert!(!app.on_shortcut(unrelated));
    assert!(app.pending_stroke().is_none());
    assert!(app.on_shortcut(next.first));
    let escape = winc_keymap::parse_spec("escape").unwrap().0;
    assert!(app.on_shortcut(escape));
    assert!(app.pending_stroke().is_none());
    if !cfg!(target_os = "macos") {
        // Cmd bindings have a separate policy; Ctrl chords must not admit unrelated commands.
        let close_all = table
            .iter()
            .find(|binding| binding.action == Action::CloseAllTabs)
            .unwrap();
        assert!(matches!(
            app.lookup_shortcut(close_all.second.unwrap(), Some(close_all.first)),
            Lookup::Run(actions) if !actions.contains(&Action::CloseAllTabs)
        ));
    }
    // Terminal documents always live in editor panes, so the workspace-table promotion must
    // stay scoped to them: a non-terminal focus resolves the shared layout key normally.
    let right = table
        .iter()
        .find(|binding| binding.action == Action::SplitRight)
        .unwrap();
    app.set_focus(Focus::Editor);
    assert!(matches!(
        app.lookup_shortcut(right.first, None),
        Lookup::Run(actions) if actions.contains(&Action::SplitRight)
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_workspace_terminal_split_and_navigation_use_editor_panes() {
    let (mut app, dir, _) = terminal_app("terminal-shared-navigation");
    app.move_terminal_to_editor();
    let source = app.editor.panes.focused;
    app.split_terminal();
    let target = app.editor.panes.focused;
    assert_ne!(source, target);
    assert!(matches!(
        app.editor.panes.tree,
        Node::Split {
            axis: Axis::Row,
            ..
        }
    ));
    assert_eq!(app.terminal.want.len(), 1);
    assert!(app.terminal.want_into.iter().all(Option::is_none));
    assert!(app.run_action(Action::PreviousTerminalPane));
    assert_eq!(app.editor.panes.focused, source);
    assert!(app.run_action(Action::NextTerminalPane));
    assert_eq!(app.editor.panes.focused, target);
    assert!(app.run_action(Action::MaximizeTerminal));
    assert!(app.editor.panes.expanded);
    assert!(!app.terminal.primary.maximized);
    assert!(!app.terminal.other.maximized);
    assert!(app.run_action(Action::MaximizeTerminal));
    assert!(!app.editor.panes.expanded);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn moving_a_terminal_to_a_split_does_not_create_or_close_a_session() {
    let (mut app, dir, file) = terminal_app("terminal-move-to-split");
    app.move_terminal_to_editor();
    let document = app.editor.active().unwrap().id;
    let source = app.editor.panes.focused;
    assert!(app.run_action(Action::MoveToSplitDown));
    let target = app.editor.panes.focused;
    assert_ne!(source, target);
    assert_eq!(app.editor.pane_tabs(source).0, [file]);
    assert_eq!(app.editor.pane_tabs(target).0, [document]);
    assert!(app.terminal.want.is_empty());
    assert_eq!(
        app.terminal
            .all_tabs()
            .map(|tab| tab.id)
            .collect::<Vec<_>>(),
        [1]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn opening_a_file_beside_a_terminal_does_not_spawn_an_extra_shell() {
    let (mut app, dir, _) = terminal_app("terminal-open-beside");
    app.move_terminal_to_editor();
    let document = app.editor.active().unwrap().id;
    let source = app.editor.panes.focused;
    let path = dir.join("src/main.rs");
    app.open_path_beside(&path);
    assert_ne!(app.editor.panes.focused, source);
    assert_eq!(
        app.editor.active().unwrap().path.as_deref(),
        Some(path.as_path())
    );
    assert!(app.editor.pane_tabs(source).0.contains(&document));
    assert!(app.terminal.want.is_empty());
    assert_eq!(app.terminal.tab_count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn shared_terminal_split_spawns_a_distinct_pty_in_the_source_directory() {
    use winc_pty::protocol::ToHelper;

    let (mut app, dir, _) = terminal_app("terminal-split-spawn");
    let cwd = dir.join("src").as_os_str().as_encoded_bytes().to_vec();
    app.terminal.tabs[0].cwd = cwd.clone();
    app.move_terminal_to_editor();
    app.config.terminal_shell_integration = Some(false);
    let original = app.editor.active().unwrap().id;
    let log = app.attach_recording_helper(&dir);
    app.split_editor(Axis::Row);
    let document = app.editor.active().unwrap().id;
    assert_ne!(document, original);
    let group = app.editor_terminal_group(document).unwrap();
    let tabs = app.terminal.group_tabs(group);
    assert_eq!(tabs.len(), 1);
    let id = tabs[0].id;
    assert_ne!(id, 1);
    assert_eq!(tabs[0].cwd, cwd);
    assert!(tabs[0].split.is_none());
    let sent = app.sent_to_helper(&log);
    let spawns: Vec<_> = sent
        .iter()
        .filter_map(|message| match message {
            ToHelper::Spawn { tab, cwd, .. } => Some((*tab, cwd)),
            _ => None,
        })
        .collect();
    assert_eq!(spawns, [(id, &cwd)]);
    assert!(
        !sent
            .iter()
            .any(|message| matches!(message, ToHelper::Close { tab: 1 }))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn new_tab_button_offers_files_and_terminals_in_the_clicked_pane() {
    let (mut app, dir, file) = terminal_app("terminal-new-tab-menu");
    // 终端启用时，标签栏「+」不再直接新建文件，而是弹出新建文件、新建终端的菜单。
    app.press_new_tab();
    let commands = menu_commands(&app);
    assert!(commands.contains(&(MenuCommand::NewUntitled, true)));
    assert!(commands.contains(&(MenuCommand::NewEditorTerminal, true)));
    // 选择「新建终端」：在当前窗格新建终端标签，而不是放进停靠面板。
    app.run_menu_command(MenuCommand::NewEditorTerminal);
    let terminal = app.editor.active().unwrap().id;
    assert!(app.editor.document(terminal).unwrap().terminal);
    assert!(
        app.editor
            .pane_tabs(app.editor.panes.focused)
            .0
            .contains(&terminal)
    );
    assert!(
        app.editor
            .pane_tabs(app.editor.panes.focused)
            .0
            .contains(&file)
    );
    assert!(app.terminal.editor_document().is_some());
    std::fs::remove_dir_all(dir).unwrap();
}
