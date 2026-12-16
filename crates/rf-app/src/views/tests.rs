//! The tests of the saved views.
//!
//! (a file of its own: the glob of the UI kit above brings GPUI's own `test` attribute in, and it
//! takes the place of the built-in one)

    use rf_core::organize::{Cmp, Condition};
    use rf_core::views::View;

    /// The files of a folder that answer a view's question: the context a file is in comes from
    /// the tags, so a view about a project sees the files tagged with it.
    #[test]
    fn a_view_gives_the_files_that_answer_its_question() {
        let dir = std::env::temp_dir().join(format!("rf-views-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "1").unwrap();
        std::fs::write(dir.join("b.txt"), "2").unwrap();

        // the tags: one file is in the project "Atlas", the other one is in no context at all
        let mut store = rf_core::tags::TagStore::default();
        let project = store.add_with("Atlas", 0x0A84FF, rf_core::tags::ContextKind::Project);
        store.toggle(&[dir.join("a.txt")], project);

        let view = View {
            id: 1,
            name: "atlas".into(),
            folder: dir.clone(),
            subfolders: false,
            join: rf_core::organize::Join::All,
            conditions: vec![Condition::Context { name: "Atlas".into(), op: Cmp::Greater }],
        };
        let facts = rf_win::organize::scan(
            &view.folder,
            view.subfolders,
            crate::organizer::classify,
            &rf_core::organize::ProtectedPaths::default(),
            &|| false,
        );
        assert_eq!(facts.len(), 2, "the folder's files");
        let now = crate::organizer::now_ms();
        let mut matched: Vec<String> = facts
            .into_iter()
            .filter(|f| {
                let mut f = f.clone();
                f.contexts = store.contexts_of(&f.path);
                view.matches(&f, now)
            })
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        matched.sort();
        assert_eq!(matched, ["a.txt"], "only the file in the project");

        // and the other way round: the file in no context at all
        let view = View { conditions: vec![Condition::Orphan], ..view };
        let facts = rf_win::organize::scan(&view.folder, view.subfolders, crate::organizer::classify, &rf_core::organize::ProtectedPaths::default(), &|| false);
        let mut matched: Vec<String> = facts
            .into_iter()
            .filter(|f| {
                let mut f = f.clone();
                f.contexts = store.contexts_of(&f.path);
                view.matches(&f, now)
            })
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        matched.sort();
        assert_eq!(matched, ["b.txt"], "the file in no context");
        let _ = std::fs::remove_dir_all(&dir);
    }
