//! The federation commands end to end: creating the document, appending, replacing,
//! disabling, removing and reordering sources as undoable steps, unit overrides with the
//! rescaled placement, point-pair alignment within tolerance, and the content-hash refresh
//! with its report (issue #2).

#![allow(clippy::unwrap_used, reason = "test code asserts on checked values")]

mod common;

use common::Env;
use serde_json::json;

#[test]
fn a_new_document_is_created_once() {
    let env = Env::new();
    let result = env.run(
        "arc_review.document.new",
        json!({"title": "Site review", "project_crs": "EPSG:25835"}),
    );

    assert_eq!(result["title"], json!("Site review"));
    assert_eq!(result["mode"], json!("linked"));
    assert_eq!(result["sources"], json!(0));
    assert_eq!(
        env.fails("arc_review.document.new", json!({})),
        "arc_review.cmd.document_exists"
    );
    assert_eq!(env.sources().len(), 0);
}

#[test]
fn the_document_root_of_starting_content_is_not_an_undo_step() {
    let env = Env::new();
    let invocation = {
        let mut invocation = arc_command::Invocation::new("arc_review.document.new", json!({}));
        invocation.initial = true;
        invocation
    };
    let outcome = arc_command::Invoker::new(&env.commands)
        .invoke(&env.document, &env.session, invocation)
        .unwrap();

    assert!(outcome.txn_id.is_some());
    // Starting content commits as bookkeeping: no undo step removes the review root.
    assert!(!env.undo());
    assert!(review_root(&env));
}

#[test]
fn appending_replacing_disabling_and_reordering_are_undoable() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");
    let b = env.append_path("Structure", "b.ifc");
    let c = env.append_path("Services", "c.ifc");
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.display_name.clone())
            .collect::<Vec<_>>(),
        ["Architecture", "Structure", "Services"]
    );

    // Replace keeps the identity and position, and clears the recorded hash.
    let result = env.run(
        "arc_review.source.replace",
        json!({"source": a.to_string(), "reference": {"path": "a2.ifc"}}),
    );
    assert_eq!(result["content_hash_cleared"], json!(false));
    assert_eq!(
        env.sources()[0].reference,
        review_model::SourceReference::Path("a2.ifc".to_owned())
    );

    // Disable, then reorder services to the front.
    env.run(
        "arc_review.source.set_enabled",
        json!({"source": b.to_string(), "enabled": false}),
    );
    env.run(
        "arc_review.source.reorder",
        json!({"source": c.to_string(), "position": 0}),
    );
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [c, a, b]
    );
    assert!(!env.sources()[2].enabled);

    // Every step undoes, one at a time, back to the empty federation, and redoes: the
    // reorder, the disable, the replace and the three appends are six steps.
    assert!(env.undo());
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [a, b, c]
    );
    assert!(env.undo());
    assert!(env.sources()[1].enabled);
    assert!(env.undo());
    assert_eq!(
        env.sources()[0].reference,
        review_model::SourceReference::Path("a.ifc".to_owned())
    );
    assert!(env.undo());
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [a, b]
    );
    assert!(env.undo());
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [a]
    );
    assert!(env.undo());
    assert!(env.sources().is_empty());
    for _ in 0..6 {
        assert!(env.redo());
    }
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [c, a, b]
    );
    assert!(!env.sources()[2].enabled);
}

#[test]
fn a_disabled_source_stays_disabled_and_the_toggle_is_undoable() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");

    env.run(
        "arc_review.source.set_enabled",
        json!({"source": a.to_string(), "enabled": false}),
    );
    assert!(!env.sources()[0].enabled);
    assert!(env.undo());
    assert!(env.sources()[0].enabled);

    // A source that is not in the federation is refused, not created.
    let missing = env.fails(
        "arc_review.source.set_enabled",
        json!({"source": "00000000-0000-7000-8000-000000000000", "enabled": true}),
    );
    assert_eq!(missing, "arc_review.cmd.source_unknown");
}

#[test]
fn removing_a_source_is_undoable_and_keeps_the_review_root() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");
    let b = env.append_path("Structure", "b.ifc");

    let result = env.run("arc_review.source.remove", json!({"source": b.to_string()}));
    assert_eq!(result["position"], json!(1));
    assert_eq!(result["sources"], json!(1));
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [a]
    );
    assert!(review_root(&env));

    assert!(env.undo());
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [a, b]
    );
    assert!(review_root(&env));
}

#[test]
fn a_unit_override_rescales_the_placement_so_a_known_point_matches() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");
    // Appended with the assumed metre: the source numbers are metres.
    assert_eq!(env.sources()[0].placement.scale(), 1.0);

    // The source in fact holds millimetres: the override rescales the placement.
    let result = env.run(
        "arc_review.source.set_unit",
        json!({"source": a.to_string(), "unit": "millimetre"}),
    );
    assert_eq!(result["effective_unit"], json!("millimetre"));
    assert_eq!(result["scale"], json!(0.001));
    // A known point of the source at 1000 on x now lies one metre from the origin.
    let image = env.sources()[0]
        .placement
        .transform_point([1000.0, 0.0, 0.0]);
    for (placed, expected) in image.into_iter().zip([1.0, 0.0, 0.0]) {
        assert!((placed - expected).abs() <= 1e-12, "{image:?}");
    }

    // Clearing the override falls back to the declared or assumed unit and scales back.
    let result = env.run(
        "arc_review.source.set_unit",
        json!({"source": a.to_string()}),
    );
    assert_eq!(result["effective_unit"], json!("metre"));
    assert_eq!(result["scale"], json!(1.0));

    // The override and its rescale are one undo step.
    env.run(
        "arc_review.source.set_unit",
        json!({"source": a.to_string(), "unit": "millimetre"}),
    );
    assert!(env.undo());
    assert_eq!(env.sources()[0].placement.scale(), 1.0);
}

#[test]
fn point_pairs_align_a_source_within_tolerance() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");

    // A quarter turn about z and ten metres on x, given by three pairs of corresponding
    // points in project coordinates.
    let quarter = std::f64::consts::FRAC_1_SQRT_2;
    let result = env.run(
        "arc_review.source.align",
        json!({
            "source": a.to_string(),
            "tolerance": 1e-6,
            "pairs": [
                {"source": [1.0, 0.0, 0.0], "target": [10.0, 1.0, 0.0]},
                {"source": [0.0, 1.0, 0.0], "target": [9.0, 0.0, 0.0]},
                {"source": [0.0, 0.0, 1.0], "target": [10.0, 0.0, 1.0]},
            ],
        }),
    );
    assert!(
        result["residuals"]
            .as_array()
            .is_some_and(|residuals| residuals
                .iter()
                .all(|residual| residual.as_f64().unwrap_or(1.0) <= 1e-6)),
        "{result}"
    );
    let placement = &env.sources()[0].placement;
    assert!((placement.translation()[0] - 10.0).abs() <= 1e-9);
    assert!((placement.rotation()[2] - quarter).abs() <= 1e-9);
    assert!((placement.rotation()[3] - quarter).abs() <= 1e-9);
    // The known point at the source origin matches its target within tolerance.
    let image = placement.transform_point([0.0, 0.0, 0.0]);
    for (placed, expected) in image.into_iter().zip([10.0, 0.0, 0.0]) {
        assert!((placed - expected).abs() <= 1e-9, "{image:?}");
    }
    // One undo step.
    assert!(env.undo());
    assert_eq!(env.sources()[0].placement.translation(), [0.0, 0.0, 0.0]);
}

#[test]
fn an_alignment_beyond_tolerance_is_refused_without_changing_the_document() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");
    let revision = env.document.snapshot().revision();

    // Two pairs whose distances differ: the best fit leaves one metre on each.
    let failed = env.fails(
        "arc_review.source.align",
        json!({
            "source": a.to_string(),
            "tolerance": 0.1,
            "pairs": [
                {"source": [0.0, 0.0, 0.0], "target": [0.0, 0.0, 0.0]},
                {"source": [1.0, 0.0, 0.0], "target": [3.0, 0.0, 0.0]},
            ],
        }),
    );
    assert_eq!(failed, "arc_review.cmd.align_tolerance");
    assert_eq!(env.document.snapshot().revision(), revision);
    assert_eq!(env.sources()[0].placement.translation(), [0.0, 0.0, 0.0]);

    // One pair alone, a degenerate set and a bad tolerance are refused too.
    let one = env.fails(
        "arc_review.source.align",
        json!({"source": a.to_string(), "tolerance": 1.0, "pairs": []}),
    );
    assert_eq!(one, "arc_review.cmd.align_invalid");
    let tolerance = env.fails(
        "arc_review.source.align",
        json!({"source": a.to_string(), "tolerance": 0.0, "pairs": [
            {"source": [0.0, 0.0, 0.0], "target": [1.0, 0.0, 0.0]},
        ]}),
    );
    assert_eq!(tolerance, "arc_review.cmd.align_invalid");
    // Four pairs name no rotation the capability fits.
    let four = env.fails(
        "arc_review.source.align",
        json!({"source": a.to_string(), "tolerance": 1.0, "pairs": [
            {"source": [0.0, 0.0, 0.0], "target": [0.0, 0.0, 0.0]},
            {"source": [1.0, 0.0, 0.0], "target": [1.0, 0.0, 0.0]},
            {"source": [0.0, 1.0, 0.0], "target": [0.0, 1.0, 0.0]},
            {"source": [0.0, 0.0, 1.0], "target": [0.0, 0.0, 1.0]},
        ]}),
    );
    assert_eq!(four, "arc_review.cmd.align_invalid");
}

#[test]
fn a_refresh_reports_and_records_content_changes_by_hash() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", &env.write("a.ifc", b"one"));
    let b = env.append_path("Structure", &env.write("b.ifc", b"two"));
    env.run(
        "arc_review.source.append",
        json!({"display_name": "Hub", "reference": {
            "hub_project": "project", "hub_file": "file", "hub_version": "version",
        }}),
    );

    // The first refresh records the hashes of the readable sources and skips the Hub one.
    let report = env.run("arc_review.federation.refresh", json!({}));
    assert_eq!(report["changed"], json!(2));
    assert_eq!(report["unchanged"], json!(0));
    assert_eq!(report["missing"], json!(0));
    assert_eq!(report["skipped"], json!(1));
    assert_eq!(report["sources"].as_array().map(Vec::len), Some(3));
    let hash_a = env.sources()[0].content_hash;
    let hash_b = env.sources()[1].content_hash;
    assert!(hash_a.is_some() && hash_b.is_some());

    // Nothing changed: every readable source is unchanged.
    let report = env.run("arc_review.federation.refresh", json!({}));
    assert_eq!(report["unchanged"], json!(2));
    assert_eq!(report["skipped"], json!(1));

    // A changed file is detected by its content hash and recorded.
    env.write("a.ifc", b"one changed");
    let report = env.run("arc_review.federation.refresh", json!({}));
    assert_eq!(report["changed"], json!(1));
    assert_eq!(report["unchanged"], json!(1));
    let new_hash_a = env.sources()[0].content_hash;
    assert_ne!(hash_a, new_hash_a);

    // Undo restores the recorded hash of the previous refresh, in one step.
    assert!(env.undo());
    assert_eq!(env.sources()[0].content_hash, hash_a);

    // A missing file keeps the recorded hash and is reported, not repaired or dropped. The
    // undo above left the recorded hash of a at the previous content, so a is changed again.
    std::fs::remove_file(env.dir.join("b.ifc")).unwrap();
    let report = env.run("arc_review.federation.refresh", json!({}));
    assert_eq!(report["missing"], json!(1));
    assert_eq!(report["changed"], json!(1));
    assert_eq!(env.sources()[1].content_hash, hash_b);

    // Refreshing chosen sources only: the missing one stays.
    let report = env.run(
        "arc_review.federation.refresh",
        json!({"sources": [a.to_string(), b.to_string()]}),
    );
    assert_eq!(report["missing"], json!(1));
    assert_eq!(report["sources"].as_array().map(Vec::len), Some(2));

    // A session without the file-read class cannot refresh.
    let mut restricted = env.session.clone();
    restricted
        .permissions
        .remove(&arc_command::Permission::FileRead);
    let invocation = arc_command::Invocation::new("arc_review.federation.refresh", json!({}));
    let denied = arc_command::Invoker::new(&env.commands)
        .invoke(&env.document, &restricted, invocation)
        .err()
        .map(|error| error.code().to_owned());
    assert_eq!(denied.as_deref(), Some("cmd.permission_denied"));
}

#[test]
fn a_source_is_only_recorded_until_a_refresh_reads_it() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let path = env.write("a.ifc", b"one");
    let a = env.append_path("Architecture", &path);
    assert!(env.sources()[0].content_hash.is_none());
    env.run("arc_review.federation.refresh", json!({}));
    assert!(env.sources()[0].content_hash.is_some());

    // Replacing the reference with the same one changes nothing; another file clears the
    // recorded hash, and the next refresh records the new content.
    let same = env.run(
        "arc_review.source.replace",
        json!({"source": a.to_string(), "reference": {"path": path}}),
    );
    assert_eq!(same["content_hash_cleared"], json!(false));
    assert!(env.sources()[0].content_hash.is_some());
    let result = env.run(
        "arc_review.source.replace",
        json!({"source": a.to_string(), "reference": {"path": "b.ifc"}}),
    );
    assert_eq!(result["content_hash_cleared"], json!(true));
    assert!(env.sources()[0].content_hash.is_none());
}

#[test]
fn commands_refuse_sources_outside_the_federation() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let unknown = "00000000-0000-7000-8000-000000000000";
    assert_eq!(
        env.fails("arc_review.source.remove", json!({"source": unknown}),),
        "arc_review.cmd.source_unknown"
    );
    assert_eq!(
        env.fails(
            "arc_review.source.reorder",
            json!({"source": unknown, "position": 0}),
        ),
        "arc_review.cmd.source_unknown"
    );
    assert_eq!(
        env.fails(
            "arc_review.source.set_unit",
            json!({"source": unknown, "unit": "metre"}),
        ),
        "arc_review.cmd.source_unknown"
    );
    assert_eq!(
        env.fails(
            "arc_review.source.append",
            json!({"display_name": "", "reference": {"path": "a.ifc"}}),
        ),
        "arc_review.cmd.name_invalid"
    );
    assert_eq!(
        env.fails(
            "arc_review.source.append",
            json!({"display_name": "A", "reference": {"path": "", "hub_project": "p"}}),
        ),
        "arc_review.cmd.name_invalid"
    );
    assert_eq!(
        env.fails(
            "arc_review.source.append",
            json!({"display_name": "A", "reference": {"path": "a.ifc", "hub_version": "v"}}),
        ),
        "arc_review.cmd.name_invalid"
    );
}

#[test]
fn reorder_positions_are_validated() {
    let env = Env::new();
    env.run("arc_review.document.new", json!({}));
    let a = env.append_path("Architecture", "a.ifc");
    let b = env.append_path("Structure", "b.ifc");

    assert_eq!(
        env.fails(
            "arc_review.source.reorder",
            json!({"source": a.to_string(), "position": 2}),
        ),
        "arc_review.cmd.position_invalid"
    );
    let result = env.run(
        "arc_review.source.reorder",
        json!({"source": a.to_string(), "position": 1}),
    );
    assert_eq!(result["position"], json!(1));
    assert_eq!(
        env.sources()
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        [b, a]
    );
}

/// True when the document holds a review document root.
fn review_root(env: &Env) -> bool {
    review_model::review_document(&env.document.snapshot()).is_some()
}
