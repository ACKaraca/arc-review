//! The registry invariants of the review commands: no command writes to a source file
//! (ADR 0001), and the registry holds the federation's commands with the permission classes
//! they need.

#![allow(clippy::unwrap_used, reason = "test code asserts on checked values")]

use arc_command::{Permission, Surface, UndoBehavior};
use review_commands::registry;

/// The command identifiers the federation registers, in registration order.
const COMMANDS: &[&str] = &[
    "arc_review.document.new",
    "arc_review.source.append",
    "arc_review.source.replace",
    "arc_review.source.set_enabled",
    "arc_review.source.remove",
    "arc_review.source.reorder",
    "arc_review.source.set_unit",
    "arc_review.source.align",
    "arc_review.federation.refresh",
];

#[test]
fn no_command_writes_to_a_source_file() {
    // Sources are read-only everywhere in Arc Review: no command may carry the file-write
    // class, so no command can write to a source file or any other file. Exports that create
    // new files arrive with the exchange area; this registry is the document and federation
    // set, and the assertion guards it against regressions.
    let commands = registry().unwrap();
    let offenders: Vec<&str> = commands
        .iter()
        .filter(|spec| spec.permissions().contains(&Permission::FileWrite))
        .map(|spec| spec.id())
        .collect();
    assert!(offenders.is_empty(), "{offenders:?}");
}

#[test]
fn the_registry_holds_the_federation_commands() {
    let commands = registry().unwrap();
    let mut ids: Vec<&str> = commands.iter().map(|spec| spec.id()).collect();
    ids.sort_unstable();
    let mut expected = COMMANDS.to_vec();
    expected.sort_unstable();
    assert_eq!(ids, expected);

    // Every command changes the document and is undoable; the refresh also reads files, and
    // only files.
    for spec in commands.iter() {
        assert!(
            spec.permissions().contains(&Permission::Edit),
            "{}",
            spec.id()
        );
        assert!(
            spec.exposure().contains(&Surface::Automation),
            "{}",
            spec.id()
        );
        assert_eq!(spec.undo(), UndoBehavior::Undoable, "{}", spec.id());
    }
    let refresh = commands.get("arc_review.federation.refresh").unwrap();
    assert!(refresh.permissions().contains(&Permission::FileRead));
    assert!(!refresh.permissions().contains(&Permission::FileWrite));
}
