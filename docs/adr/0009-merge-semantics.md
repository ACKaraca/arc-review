# 0009 Merge review data and partial models of one source

- Status: Proposed — the maintainer rules on this record (OQ-01)
- Scope: `review-model`, `review-commands`; RV-FED-006, RV-FED-007; see
  [open questions](../product/open-questions.md) and the capability text in
  [federation](../product/capabilities/01-federation.md)

## Context

Two coordinators work on one project: one reviews the structure, the other the services. Their review
documents hold viewpoints, sets, appearance rules, markups, comments and clash tests built on the same
model, and each also holds a partial model of it — one exported the building with the core, the other
without it. Bringing that work together (RV-FED-006) and combining the two partial models of one
source (RV-FED-007) are phase 1 features, so the rules must be decided before the feature freeze:
which object wins when both documents hold one, when two objects are the same object, and what happens
to a reference whose item no longer exists in the other document.

Two answers are not acceptable. Matching everything by name loses the difference between "the same
viewpoint under a new name" and "a different viewpoint that happens to be called *Level 2*", and
merging by taking the incoming document's objects and appending them produces doubles of every set and
every test. Both make the merged document untrustworthy, which is worse than a refused merge.

The question is open as OQ-01. This record is the draft decision material: it states the rules, the
policy choices offered to the user and the test cases that must pass. It is not accepted until the
maintainer rules.

## Decision

1. **Merge is one command in one transaction.** It reads another `.arcrev` document and writes into
   the current document only; the incoming file is opened read-only and never modified. A failed
   validation rejects the whole merge, so a merged document is either complete or unchanged. Undo
   reverts a merge in one step.
2. **The current document is the authority.** Objects that already exist in it keep their identifiers,
   their history and their author. The incoming document contributes objects that do not exist and
   reports what it could not contribute.
3. **Matching runs in three stages, in this order.** A stage that matches decides, and later stages
   are not consulted for that object:
   1. **Identifier.** Equal 128-bit object identifiers mean the same object. No exception.
   2. **Natural key.** Different identifiers but an equal natural key mean the same object with a
      duplicate identity, which is what the user policy below decides about. Natural keys are per
      kind, as listed in the table below, and are always derived from user-visible content, never from
      storage details.
   3. **No third stage.** Names alone are never a match. A viewpoint and a set with the same name are
      different objects, and two viewpoints with equal cameras but different names are different
      objects.
4. **The duplicate policy is chosen before the merge and applies to the whole merge.** The user picks
   `skip` or `rename`:

   | Policy | Natural-key duplicate | Report |
   |---|---|---|
   | `skip` | The incoming object is not imported; the existing object stays as it is | Counted as skipped, with the reason "duplicate of an existing object" |
   | `rename` | The incoming object is imported as a new object under its incoming identifier, with the next free suffix (`Name (2)`, `Name (3)`) applied to its name | Counted as renamed, with the old and new name |

   A per-kind policy is not offered: two policies in one merge make the summary unreadable and the
   result unpredictable.
5. **The current document wins inside one identifier.** When both documents hold an object with the
   same identifier and different content, the current object is kept and the difference is reported as
   a conflict naming both revisions. Silently overwriting reviewed work is never acceptable, and the
   merge has no "replace" mode: a user who wants the incoming version deletes the current object
   first, which is a deliberate act.
6. **References are remapped, never dropped.** Every reference to a model source or a scene item is
   resolved against the current federation:
   - An incoming source whose content hash equals a source of the current document resolves to that
     source; its item keys are remapped to the current source identifier with the element identifier
     unchanged.
   - An incoming source that the current document lacks is offered for appending, in federation order,
     with its reader options and placement; declining it leaves the objects that depend on it listed
     as unresolved rather than imported with broken references.
   - An object whose keys do not resolve in the current federation is still imported when its own
     fields allow it, with those references listed as unresolved, in the same place a refresh would
     report them. Nothing is deleted, and nothing is imported as if it resolved.
7. **Partial models of one source combine as a view, not a rewrite** (RV-FED-007). Two sources combine
   when both declare the same originating model identifier and their item keys match:
   - The document gains a combined subtree object that names both sources and its own identifier; both
     source objects stay in the federation with their caches, placements and reader options, and
     review data that references either source's keys keeps resolving through an alias.
   - Items present in both exports appear once in the tree; an item present in one appears there once.
     The scene shows the union, with each item drawn from the export that carries it.
   - Property values that conflict are kept under both sources' property sets, named after their
     source, so the inspector shows both from the combined node. No value is chosen silently.
   - Combining is reversible: uncombining restores the two subtrees, and no cache is rebuilt.
   - Items present in both but with different geometry are not merged into one item: they are listed
     as a geometry conflict in the merge report and both are shown, because choosing one would hide a
     difference the reviewer must see.
8. **The summary is part of the result, not a log line.** It lists, per object kind, what was added,
   skipped, renamed and conflicting, what was unresolved, and which sources were appended or
   declined. The summary is stored in the document's history for the merge operation, exportable, and
   the same merge of the same two documents produces the same counts regardless of which was opened
   first.
9. **Merge never changes the source models and never converts anything.** Appending a source because
   the merge needs it starts a normal conversion through the reader pipeline; a conversion failure
   leaves the merge applied with that source reported as failed, and the user can retry it.
10. **Invariants hold after the merge.** The result is validated against the document invariants of the
    [domain model](../architecture/domain-model.md); a violation rejects the merge. Examples: a clash
    result in two groups, a group holding results of another test, a task ending before it starts, a
    set folder cycle.

### Natural keys

| Object | Natural key |
|---|---|
| Viewpoint | Folder path plus name |
| Set folder | Parent path plus name |
| Selection set | Folder path, name and the digest of its sorted member keys |
| Search set | Folder path, name and the digest of its query |
| Appearance rule set | Name and the digest of its ordered rules |
| Visibility state, appearance override, section state | Owner path plus kind; two documents rarely hold one, and equal identifiers cover the usual case |
| Markup | Owner plus the digest of its redline geometry |
| Tag | Owner plus number |
| Comment thread | Owner plus the digest of its first comment (author, time, text) |
| Measurement | Owner plus kind plus the digest of its points |
| Clash test | Name plus the digests of both sides and of its rules |
| Clash group | Test plus name |
| Check rule set | Name plus the digest of its rules |
| Issue | BCF topic GUID; a topic without a GUID falls back to title, status and creation time |
| Task | Name plus parent path plus planned start |
| Takeoff record | Catalog item path plus the digest of its origin keys |
| Attachment link | Target kind plus target reference plus label |

Digests are BLAKE3-256 over the canonical serialization of the object's fields, so a natural key is
comparable across machines and stable against field reordering.

### Test cases

| Case | Setup | Expected |
|---|---|---|
| Duplicate viewpoint under `skip` | Both documents hold a viewpoint named *Level 2 entrance* in the same folder, different identifiers, different cameras | One viewpoint after the merge, counted as skipped with the duplicate reason, camera unchanged |
| Duplicate viewpoint under `rename` | As above with the rename policy | Two viewpoints, the incoming one named *Level 2 entrance (2)*, both cameras intact |
| Same viewpoint by identifier | Equal identifier, camera changed in the incoming document | Current camera kept, one conflict entry naming both revisions |
| Same name, different object | A viewpoint and a selection set share a name | Both imported, no duplicate detected |
| Duplicate set with different membership | Equal folder and name, different member keys | Duplicate detected through the member digest, policy applied |
| Duplicate clash test with different sides | Equal name, different side queries | Duplicate detected, policy applied, no results attached to the wrong test |
| Duplicate comment thread | Equal owner and first comment | One thread after the merge, both later comments reported as a conflict |
| Partial models of one source | Two exports with 100 and 80 items, 60 in both, one conflicting material property | Union of 120 items, 60 shown once, the conflict under both source property sets, count matches |
| Partial model with different geometry | Same item key, geometry differing beyond tolerance | Both items shown, one geometry-conflict entry, no silent choice |
| Unresolved keys | Incoming viewpoint references an element absent from the current federation | Viewpoint imported, reference listed as unresolved, nothing deleted |
| Missing source | Incoming objects depend on a source not in the current document, user appends it | Source appended in federation order, keys remapped, no unresolved entries left |
| Missing source declined | Same, user declines | Objects imported, every dependent reference listed as unresolved |
| Invariant violation | Incoming document holds a clash result in two groups | Merge rejected as a whole, current document unchanged, reason named |
| Empty merge | Merging a document into itself | Nothing added, everything reported as skipped, no identifier changed |
| Undo | Merge then undo once | Document identical to the state before the merge |
| Order independence | Merge A into B, and B into A, in two copies | Equal added and skipped counts per kind, equal unresolved lists |

## Consequences

- A merged document can be trusted: no object is duplicated by accident, no reviewed value is
  overwritten, and every reference that does not resolve is visible.
- Users must choose a policy before a merge, which is a decision they can make once per merge and
  which the summary then explains.
- Natural keys must be maintained per object kind and kept stable; adding a kind without one is a
  defect, and the merge refuses to import such an object rather than matching it by name.
- Combining partial models needs an alias object in the document schema, a new object type that the
  document format must carry before phase 3.
- The merge report becomes another output whose format must be versioned and tested.

## Alternatives considered

- **Match by name only.** Rejected: names are duplicated, translated and reused per level, so it both
  imports doubles and merges distinct objects.
- **Match by identifier only.** Rejected: two independently authored documents rarely share
  identifiers, so every set, test and viewpoint would arrive as a duplicate, and the user would have
  to clean up by hand — the outcome the feature exists to prevent.
- **Always duplicate and let the user sort it out.** Rejected: a merge that doubles a hundred sets is
  not usable and leaves the document in a state nobody reviews.
- **Incoming document wins on conflicts.** Rejected: it overwrites reviewed work without consent.
- **Rewrite the federation to one combined source with a merged cache.** Rejected: it destroys the
  provenance of each partial model, requires conversion, and makes uncombining impossible.
- **Merge at the file level by concatenating documents.** Rejected: it cannot remap references, cannot
  validate invariants and cannot produce a summary.

## Reopen when

Teams need selective merges per object kind, a three-way merge against a common ancestor becomes
necessary for concurrent work on one document, or Arc Hub takes over merging server-side and imposes
its own identifier rules.
