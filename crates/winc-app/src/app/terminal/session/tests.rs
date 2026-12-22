//! 终端现场的测试：混合标签位置、原始栏份额和连续的 shell 启动条目。

use super::*;
use winc_editor::Editor;

#[test]
fn mixed_positions_skip_ephemeral_tabs_and_shell_entries_stay_grouped() {
    let mut editor = Editor::default();
    let a = editor.open_pending(std::path::Path::new("/p/a.rs"));
    let a = editor.documents[a].id;
    editor.show_output("temporary", "output");
    let first = editor.new_terminal("first");
    let first = editor.documents[first].id;
    editor.show_output("unpersisted", "output");
    let b = editor.open_pending(std::path::Path::new("/p/b.rs"));
    let b = editor.documents[b].id;
    let second = editor.new_terminal("second");
    let second = editor.documents[second].id;
    let mut app = App::for_test(editor, winc_config::Config::default());
    let mut second_group = groups::TermGroup::empty(0.4);
    second_group.editor = Some(second);
    let mut first_group = groups::TermGroup::empty(0.7);
    first_group.editor = Some(first);
    app.terminal.groups = vec![second_group, first_group];
    app.terminal.want = vec![
        b"/p/first-one".to_vec(),
        b"/p/second".to_vec(),
        b"/p/first-two".to_vec(),
    ];
    app.terminal.want_groups = vec![1, 0, 1];
    app.terminal.want_names = vec!["one".into(), "second".into(), "two".into()];
    app.terminal.want_shells = vec![Some("sh".into()), None, Some("bash".into())];

    let saved = app.terminal_session_with_tabs(&[(a, 0), (b, 1)]).unwrap();
    assert_eq!(
        saved.tabs,
        ["/p/second", "/p/first-one", "/p/first-two"].map(PathBuf::from)
    );
    assert_eq!(saved.names, ["second", "one", "two"]);
    assert_eq!(saved.shells, ["", "sh", "bash"]);
    assert_eq!(saved.groups[0].tabs, 1);
    assert_eq!(saved.groups[1].tabs, 2);
    assert_eq!(saved.groups[0].share, 0.4);
    assert_eq!(saved.groups[1].share, 0.7);
    assert_eq!(
        saved.groups[0].editor,
        Some(TerminalEditor {
            pane: 0,
            tab: 3,
            active: true
        })
    );
    assert_eq!(
        saved.groups[1].editor,
        Some(TerminalEditor {
            pane: 0,
            tab: 1,
            active: false
        })
    );
    assert!(!saved.open);
}

fn pending_app() -> App {
    App::for_test(
        Editor::default(),
        winc_config::Config {
            terminal_enabled: Some(true),
            ..winc_config::Config::default()
        },
    )
}

#[test]
fn pending_terminal_is_an_editor_document_and_saves_before_spawn() {
    let mut app = pending_app();
    let cwd = os_bytes(std::env::temp_dir().as_os_str());
    app.new_terminal_tab_with(cwd.clone(), Some("chosen-shell".into()));
    let document = app.editor.active().unwrap().id;
    assert!(app.editor.document(document).unwrap().terminal);
    let group = app.editor_terminal_group(document).unwrap();
    assert_eq!(app.terminal.want_groups, [group]);
    assert_eq!(app.terminal.want, [cwd]);
    assert!(app.terminal.want_editor.iter().all(Option::is_none));
    assert!(!app.terminal.primary.open && !app.terminal.other.open);
    let saved = app.terminal_session_with_tabs(&[]).unwrap();
    assert_eq!(saved.shells, ["chosen-shell"]);
    assert_eq!(
        saved.groups[0].editor,
        Some(TerminalEditor {
            pane: 0,
            tab: 0,
            active: true,
        })
    );
    app.close_editor_terminal_session(document);
    app.editor.close_everywhere(document);
    assert!(app.terminal.want.is_empty());
    assert!(app.terminal.want_shells.is_empty());
    assert!(app.terminal_session_with_tabs(&[]).is_none());
}

#[test]
fn pending_split_has_tree_placement_and_closing_it_keeps_the_other_request() {
    use crate::app::workspace::panes::TabDrop;
    let mut app = pending_app();
    app.new_editor_terminal(Some("first-shell".into()));
    let first = app.editor.active().unwrap().id;
    app.new_editor_terminal_at(
        b"second-dir".to_vec(),
        Some("second-shell".into()),
        TabDrop::Split {
            pane: app.editor.panes.focused,
            axis: winc_editor::panes::Axis::Row,
            before: false,
        },
    );
    let second = app.editor.active().unwrap().id;
    assert_ne!(first, second);
    assert_eq!(app.editor.panes.tree.panes().len(), 2);
    let saved = app.terminal_session_with_tabs(&[]).unwrap();
    assert!(saved.groups.iter().all(|group| group.editor.is_some()));
    assert_eq!(saved.groups[0].editor.unwrap().pane, 0);
    assert_eq!(saved.groups[1].editor.unwrap().pane, 1);
    app.close_editor_terminal_session(second);
    app.editor.close_everywhere(second);
    assert_eq!(app.terminal.want.len(), 1);
    assert_eq!(app.terminal.want_shells, [Some("first-shell".into())]);
}

#[test]
fn legacy_closed_dock_restore_creates_editor_markers_and_preserves_pending_metadata() {
    let mut app = pending_app();
    let host = winc_backend::Target::new("restore-editor-terminals").unwrap();
    let cwd = winc_backend::virtual_path(&host, b"/home/me");
    let session = TerminalSession {
        tabs: vec![cwd.clone(), cwd.clone()],
        names: vec!["first".into(), "second".into()],
        shells: vec!["/bin/sh".into(), "/bin/bash".into()],
        outputs: vec!["first-output".into(), "second-output".into()],
        active: 1,
        open: false,
        ..TerminalSession::default()
    };
    app.restore_terminal(&session);
    assert_eq!(
        app.editor
            .documents
            .iter()
            .filter(|doc| doc.terminal)
            .count(),
        2
    );
    assert!(
        app.terminal
            .want_groups
            .iter()
            .all(|&at| app.terminal.editor_at(at).is_some())
    );
    assert_eq!(
        app.terminal.want,
        [os_bytes(cwd.as_os_str()), os_bytes(cwd.as_os_str())]
    );
    assert_eq!(app.terminal.want_names, session.names);
    assert_eq!(app.terminal.want_outputs, session.outputs);
    assert_eq!(
        app.terminal.want_shells,
        [Some("/bin/sh".into()), Some("/bin/bash".into())]
    );
    assert_eq!(
        app.editor.active().unwrap().title.as_deref(),
        Some("second")
    );
    let saved = app.terminal_session_with_tabs(&[]).unwrap();
    assert!(
        saved
            .groups
            .iter()
            .all(|group| group.editor.is_some() && !group.other_dock)
    );
    assert_eq!(saved.active, 1);
    assert!(!app.terminal.primary.open && !app.terminal.other.open);
    app.restore_terminal(&session);
    assert_eq!(app.terminal.want.len(), 2);
}

#[test]
fn legacy_other_dock_group_is_migrated_without_opening_either_dock() {
    let mut app = pending_app();
    app.restore_terminal(&TerminalSession {
        tabs: vec![std::env::temp_dir(), std::env::temp_dir()],
        names: vec!["left".into(), "right".into()],
        groups: vec![TerminalGroup {
            tabs: 2,
            share: 1.0,
            editor: None,
            other_dock: true,
        }],
        open: true,
        other_open: true,
        other_maximized: true,
        ..TerminalSession::default()
    });
    assert_eq!(
        app.editor
            .documents
            .iter()
            .filter(|doc| doc.terminal)
            .count(),
        2
    );
    assert_eq!(app.terminal.want_groups.len(), 2);
    assert_ne!(app.terminal.want_groups[0], app.terminal.want_groups[1]);
    assert!(!app.terminal.primary.open && !app.terminal.other.open);
    assert!(
        app.terminal_session_with_tabs(&[])
            .unwrap()
            .groups
            .iter()
            .all(|group| group.editor.is_some() && !group.other_dock)
    );
}

#[test]
fn terminal_focus_toggle_and_aux_toggle_do_not_create_dock_shells() {
    let mut app = pending_app();
    app.click_terminal_button();
    assert!(app.terminal.want.is_empty());
    assert!(!app.terminal.primary.open);
    app.toggle_terminal();
    let document = app.editor.active().unwrap().id;
    app.editor.new_untitled();
    app.set_focus(Focus::Editor);
    app.toggle_terminal();
    assert_eq!(app.editor.active().unwrap().id, document);
    assert_eq!(app.terminal.want.len(), 1);
    app.move_terminal_to_panel();
    assert!(app.editor_terminal_group(document).is_some());
    assert!(!app.terminal.primary.open && !app.terminal.other.open);
}

#[test]
fn queued_run_owns_a_document_and_closing_it_cancels_the_run() {
    let mut app = pending_app();
    let entry = run::RunEntry {
        folder: std::env::temp_dir(),
        config: winc_config::RunConfig {
            name: "pending-run".into(),
            command: "echo".into(),
            args: vec!["hello".into()],
            cwd: None,
            env: Vec::new(),
        },
        detected: false,
        install: None,
        plugin: None,
        debug: false,
    };
    app.start_run(entry.clone());
    let document = app.editor.active().unwrap().id;
    assert_eq!(app.terminal.run_queue.len(), 1);
    assert_eq!(app.terminal.run_queue[0].document, document);
    app.start_run(entry);
    assert_eq!(app.terminal.run_queue.len(), 1);
    assert_eq!(app.editor.active().unwrap().id, document);
    app.close_editor_terminal_session(document);
    app.editor.close_everywhere(document);
    assert!(app.terminal.run_queue.is_empty());
    assert!(app.terminal.want.is_empty());
    assert!(!app.terminal.primary.open && !app.terminal.other.open);
}

#[test]
fn pending_editor_session_round_trip_reuses_restored_markers() {
    let mut app = pending_app();
    app.new_editor_terminal(Some("pending-shell".into()));
    let saved = app.terminal_session_with_tabs(&[]).unwrap();
    let session = Session {
        terminal: Some(saved.clone()),
        ..Session::default()
    };
    let mut editor = Editor::default();
    let markers =
        crate::app::lifecycle::backup::restore_session_panes(&mut editor, &session, &[], &[]);
    let document = markers[0].unwrap();
    let mut restored = App::for_test(editor, app.config.clone());
    restored.terminal.groups = vec![groups::TermGroup {
        editor: Some(document),
        ..groups::TermGroup::empty(1.0)
    }];
    restored.restore_terminal(&saved);
    assert_eq!(restored.editor.documents.len(), 1);
    assert_eq!(
        restored
            .terminal
            .editor_at(restored.terminal.want_groups[0]),
        Some(document)
    );
    assert_eq!(
        restored.terminal_session_with_tabs(&[]).unwrap().groups,
        saved.groups
    );
}

#[test]
fn crashed_helper_restart_keeps_pending_document_and_request() {
    let mut app = pending_app();
    app.new_editor_terminal(Some("pending-shell".into()));
    let document = app.editor.active().unwrap().id;
    let cwd = app.terminal.want[0].clone();
    app.terminal.crashed = true;
    app.restart_terminal_tab();
    assert_eq!(app.terminal.want, [cwd]);
    assert_eq!(app.terminal.want_shells, [Some("pending-shell".into())]);
    assert_eq!(
        app.terminal.editor_at(app.terminal.want_groups[0]),
        Some(document)
    );
    assert_eq!(app.editor.documents.len(), 1);
    assert!(!app.terminal.primary.open && !app.terminal.other.open);
}

#[test]
fn restarting_an_editor_shell_reuses_its_document_and_queue_group() {
    let mut app = pending_app();
    app.new_editor_terminal(None);
    let document = app.editor.active().unwrap().id;
    let group = app.editor_terminal_group(document).unwrap();
    app.terminal.want.clear();
    app.terminal.want_groups.clear();
    app.terminal.want_shells.clear();
    let mut tab = TermTab::new(
        7,
        Size {
            cols: 80,
            rows: 24,
            width: 640,
            height: 384,
        },
    );
    tab.name = "keep-name".into();
    tab.cwd = os_bytes(std::env::temp_dir().as_os_str());
    tab.shell = Some("keep-shell".into());
    tab.ended = Some(TabEnd::Disconnected);
    app.terminal.tabs.push(tab);
    app.terminal.group_at = group;
    app.restart_terminal_tab();
    assert_eq!(app.editor.documents.len(), 1);
    assert_eq!(app.editor.active().unwrap().id, document);
    assert_eq!(app.terminal.want.len(), 1);
    assert_eq!(app.terminal.want_shells, [Some("keep-shell".into())]);
    assert_eq!(app.terminal.want_names, ["keep-name"]);
    assert_eq!(
        app.terminal.editor_at(app.terminal.want_groups[0]),
        Some(document)
    );
}

#[test]
fn terminal_creation_and_shutdown_leave_auxiliary_outline_available() {
    let mut app = pending_app();
    app.config.outline_position = Some(winc_config::OutlinePosition::Bottom);
    app.show_outline_tab();
    let dock = app.aux_tab_dock(crate::app::AuxTab::Outline);
    assert!(app.terminal.dock(dock).open);
    app.new_editor_terminal(None);
    assert!(app.outline_tab_shown());
    app.stop_terminal();
    assert!(app.outline_tab_shown());
    assert!(app.terminal.dock(dock).open);
    assert!(app.terminal.want.is_empty());
    assert!(app.editor.documents.iter().all(|doc| !doc.terminal));
}
