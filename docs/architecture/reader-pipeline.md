# Reader pipeline

The path from a model source file to a usable scene: format detection, reader options, parsing into
a neutral model, mapping into scene items, cache writing, key quality and the loss report — plus the
corpus that proves a reader works and the readers that are still waiting for their foundation.

This document owns the **mapping** (what a neutral model becomes in a scene cache) and the review
side of the **loss report**. The format bytes belong to [scene cache format](scene-cache-format.md),
the identities to [item keys](item-keys.md), the formats and their fidelity levels to
[interoperability](interoperability.md), and the scaling targets to [large models](large-models.md).

Implementation: `arc-io-*` crates in `arc-core` parse formats into neutral models; `review-io` maps
them; `review-scene` writes and reads caches; `review-model` records the source, its content key and
the loss report.

## Stages

```mermaid
flowchart LR
  detect["1 Detect format"] --> options["2 Normalize options"]
  options --> parse["3 Parse to neutral model"]
  parse --> report1["Loss items: format"]
  parse --> check["4 Validate neutral model"]
  check --> map["5 Map to scene items"]
  map --> report2["Loss items: mapping"]
  map --> keys["6 Item keys and key quality"]
  keys --> cache["7 Write scene cache"]
  cache --> record["8 Record source, content key, loss report"]
  record --> scene["9 Scene and model tree available"]
  warm["Warm cache found by content key"] --> scene
```

| Stage | Input | Output | Failure |
|---|---|---|---|
| 1 Detect format | File extension, declared type and the first bytes | Reader identifier and candidate version | No reader: report the format and how to exchange it, load nothing (RV-FED-034) |
| 2 Normalize options | Reader defaults, document defaults, per-source overrides | Canonical option bytes and the limits profile | An option outside its declared range is rejected before parsing (RV-FED-033) |
| 3 Parse | Source bytes as a bounded buffer | Neutral model plus format loss items | Stable `io.*` error; no cache is written |
| 4 Validate | Neutral model | Accepted model with hierarchy, units and identifiers checked | A structurally invalid model is reported, not repaired silently |
| 5 Map | Neutral model | Items, property rows, geometry, instances, datum, materials | Unrepresentable content becomes a mapping loss item |
| 6 Keys | Items | Item keys and key-quality counts | A duplicate identifier is disambiguated, never dropped ([item keys](item-keys.md#derived-and-positional-keys)) |
| 7 Write cache | Mapped scene | Cache file under its content key | A write that cannot be reproduced is aborted, not keyed |
| 8 Record | Cache header, reports | Model source with content key, statistics and loss report | The document keeps the source with the reason it failed |
| Cancel | Any stage | Nothing written, temporary file removed | Reported as a cancelled conversion (RV-FED-001) |

Cancellation is checked at the same points in every stage, so cancelling a conversion of a large
source leaves no cache file, no partial source entry and no orphan temporary file.

### Warm path

Opening a document resolves every source in this order and stops at the first hit:

1. The content key recorded in the document, looked up in the cache directory.
2. The same key in the embedded caches of a packaged document.
3. The same key from Arc Hub.

Stages 1 to 7 run only when all three miss. A warm open therefore parses no source file, reads no
source header and touches no source path — the acceptance criterion of issue #3 is exactly this
statement, and the test is an instrumented file system that records every open of a source path.

## Reader options

Options are typed, declared by each reader with a stable identifier, a type, a default and a range,
and shown per source with the document defaults behind them (RV-FED-033).

| Option class | Examples |
|---|---|
| Content selection | Include hidden or frozen objects, read lines and points, read annotations, hierarchy depth |
| Geometry | Tessellation tolerance, curve segmentation, weld tolerance, level-of-detail generation |
| Units | Default unit when the source declares none, unit override handling |
| Bounded reading | Limits profile, maximum nesting depth, maximum element count |

The canonical form hashed into the content key is:

```
u32le count || for each option in ascending identifier order:
    u32le identifier || 1 byte type tag || value
```

with `value` as `u64` for integers and flags, `f64` little-endian for reals, and `u32le length` plus
UTF-8 bytes for text. Options equal to their default are omitted, so a reader that gains an option
does not invalidate existing caches until someone changes it. Text values are stored as UTF-8 without
normalization, and a text option whose value the reader would interpret as a path is rejected because
a path would make the key depend on a machine.

The limits profile is hashed separately by the [content key formula](scene-cache-format.md#content-key)
because it decides truncation, and therefore bytes, without being a user option.

## Neutral model to scene cache

The mapping is the part Arc Review owns; the format crate decides only what the file means.

| Neutral model element | Scene cache | Notes |
|---|---|---|
| Hierarchy node the tree shows | One scene item, in preorder, parent before child | The source's own structure is kept: spatial structure for IFC, layers and blocks for DXF and DWG, assembly for STEP, node hierarchy for glTF and OpenUSD (RV-TREE-001) |
| Node that only groups (a storey with no body, a layer) | Scene item of kind container, no geometry | Keeps the tree faithful without inventing geometry |
| Body, part or face set with geometry | Scene item of kind object with an instance reference | Geometry that is identical to another item's becomes one shared cluster group |
| B-rep face, extrusion, sweep, Boolean result | Triangles in a cluster, tessellated to the tolerance | Tessellation loss is reported once per geometry kind with a count, not per triangle |
| Polyline, arc, spline read as a line | Line segments in the lines section | Segments keep their item so they can be picked, measured and hidden |
| Point or point cloud scan | Points, or one octree per scan | A scan is one scene item; octree nodes are geometry, not items |
| Text and annotation | Text records with position, size and color | Shown as view data, never as editable content |
| Block, cell, assembly instance, glTF node instance | Instance record with a transform and a reference to a shared cluster group | Deduplicated by mesh hash, so a block used a thousand times costs one mesh |
| Material, color, transparency from the source | Material record, referenced by instance and item | Appearance rules and overrides stay in the document |
| Property set, quantity set, classification reference | Property set with typed rows in the property store | Values keep type and unit; source names are preserved, never renamed into an Arc vocabulary |
| Type or style object with instances | Property set of the type, plus a reference from instance items | Enables the inspector's navigation from instance to type (RV-TREE-019) |
| Declared unit | Header unit and the conversion to metres | No unit means the reader's default unit and a reported assumption (RV-FED-018) |
| Map conversion, survey point, CRS record | Metadata section | Used by the federation to place the source by its own georeference (RV-FED-023) |
| Grid and level datum | Datum section | Read as navigable datum objects (RV-TREE-011) |
| Layer state, hidden flag, frozen layer | Item flag, not an appearance override | The document decides visibility; a source's own state is shown as a starting point |
| Sheet, layout or page | Not a scene item; a drawing source instead | Sheets are read by the drawing path, not the scene path |
| Content with no scene representation | Loss item with reason, count and one example | Never dropped without an entry |

Two mapping rules keep the result checkable:

1. **One item per node, in source order.** The mapping never reorders siblings, never inserts
   grouping items the source does not have, and never merges nodes into one item. A scene item count
   per source is therefore predictable from the neutral model and assertable in the corpus.
2. **No invented semantics.** A property is mapped from a named source property, and a quantity is
   stored with the unit the source declared. When a format has no property for a value the
   application wants, the inspector computes a derived property at read time instead of storing it in
   the cache (RV-TREE-018).

## Loss report

A conversion always writes a loss report, also when nothing was lost. The report has two layers, and
each fact exists in one place.

### Entry level: the interchange report

The item list, its reason codes, outcomes, severities, aggregation and bounds are defined once in
`arc-core` and are not restated here:

- Types and the bounded aggregator: `arc-io-common`'s loss module.
- JSON form and its published schema:
  [`schemas/loss-report.schema.json`](https://github.com/ACKaraca/arc-core/blob/main/schemas/loss-report.schema.json),
  specified in [arc-core's interchange document](https://github.com/ACKaraca/arc-core/blob/main/docs/architecture/interchange.md#loss-reports).

The format reader contributes its own reason codes, the mapping contributes codes under the
`review.mapping.` prefix, and the cache writer contributes codes under the `review.cache.` prefix.
Codes are stable and never renamed; a retired code stays reserved.

| Stage | Reason code examples | Outcome |
|---|---|---|
| Format reader | An entity type without a representation, a geometry definition that failed to evaluate, an encoding replaced | `dropped`, `failed` |
| Mapping | A property value that cannot be stored in a typed column, a datum the cache has no place for, a material factor outside its stored range | `dropped`, `approximated` |
| Mapping | Tessellation of a curved surface at a tolerance, a unit assumed, a text truncated to the format limit | `approximated` |
| Keys | A derived, positional or duplicate-resolved identifier | `approximated` with a warning |
| Cache | A level-of-detail chain not built because the budget stopped simplification | `dropped` with an info severity |

Failed geometry does not remove the item: the item keeps its identity, its properties and its place
in the tree, with no geometry reference and an `error` entry naming the geometry kind. A reviewer can
select it, find it in the tree and attach a comment to it, which is the point of reporting rather than
skipping.

### Source level: the document record

The review document stores one report per conversion of a model source:

| Field | Content |
|---|---|
| Source | Model source identifier and display name |
| Conversion | Content key, reader identifier and version, mapping version, canonical options, limits profile |
| Summary | The five outcome counts, copied from the report header so the source list can show loss without opening the report |
| Entries | Every aggregated item of the interchange report, plus an `item key` where the example belongs to a scene item, so the inspector can select the affected element |
| Bridge | Name of a licensed bridge when one produced the data, so a source converted through a bridge is attributable |
| Time | When the conversion ran |

Rules the record follows:

1. **Written always**, including for a conversion that lost nothing, so "no report" is impossible and
   an empty report means a clean conversion (RV-FED-035).
2. **Bounded and ordered.** Entries are ordered by reason code and record kind, never by discovery
   order, so two runs of the same conversion produce the same report body.
3. **Viewable and exportable.** The report is available per model source in the application and
   exportable as JSON and CSV (RV-FED-035, RV-XCHG-007).
4. **Consistent with the cache.** The summary in the cache header equals the summary of the stored
   report; a mismatch is a defect and a test asserts it.
5. **Not a substitute for failure.** A conversion that produced no cache reports its error as a
   source load failure, not as a loss item.
6. **Replaced, not appended.** A reconversion replaces the previous report for that content key; the
   document keeps the report of the cache it is actually using.

## Readers and their foundation

Phase 1 requires four readers (RV-FED-027 to RV-FED-030). The readers live in `arc-core`; this
repository supplies the mapping, so a reader can only be mapped once its crate exists.

| Reader | Capability | Format crate | State in `arc-core` today | Mapping here |
|---|---|---|---|---|
| IFC 2x3, IFC4, IFC4.3 | RV-FED-027 | `arc-io-ifc` | Present | Phase 1 |
| DXF and DWG (read) | RV-FED-028 | `arc-io-dxf`, `arc-io-dwg` | Present | Phase 1 |
| glTF, GLB, OBJ, STL, PLY, 3MF, COLLADA | RV-FED-030 | `arc-io-mesh` | Present | Phase 1 |
| STEP AP203, AP214, AP242 | RV-FED-029 | `arc-io-step`, tessellation from `arc-brep` | **Absent** | Waiting |
| OpenUSD | RV-FED-030 (phase 3) | `arc-io-usd` | Absent | Phase 3 |
| Point clouds | RV-FED-031 (phase 3) | `arc-io-pointcloud` | Absent | Phase 3 |

### STEP is waiting for its dependency

The STEP reader (RV-FED-029) cannot be specified further than this document's mapping table, and it
cannot be implemented, until `arc-core` provides `arc-io-step` and the `arc-brep` tessellation the
reader depends on. Neither crate exists in the `arc-core` workspace at the time of writing: its
members are `arc-io-ifc`, `arc-io-dxf`, `arc-io-dwg`, `arc-io-mesh`, `arc-io-pdf` and
`arc-io-common` among the interchange crates, and `arc-brep` appears only as a planned layer in
[the architecture overview](overview.md).

What follows from that, and is deliberately left open:

- The STEP row of the corpus table below is empty, so the acceptance criterion "corpus tests pass for
  item counts, item keys, properties and bounds per reader" covers IFC, DXF, DWG and the mesh formats
  only for this issue.
- The item-key shape for STEP (product path plus instance identifier) is specified in
  [item keys](item-keys.md#source-identifiers-by-reader) so the key type and its text form do not have
  to change when the reader arrives.
- Adding `arc-io-step` or `arc-brep` is a new-crate decision in `arc-core` and belongs to the
  maintainer, not to this repository. Nothing here blocks on writing the STEP reader as part of
  issue #3, and no partial STEP support is planned: a reader that produced assemblies without
  tessellated geometry would misrepresent fidelity.

## Corpus

A reader is proven by files with known answers, not by opening a large model once. Each corpus case is
one file plus one expectation file, and every case records where it came from and under which license.

| Field in the corpus manifest | Content |
|---|---|
| Path | Location under the fixtures directory of this repository |
| Reader | Reader identifier the case exercises |
| Origin | `generated` with the generator named, or the source of a contributed file |
| License | The license line of the file, or the permission recorded for a contributed file |
| Expectation | Companion `.json` file: item count, item count per hierarchy level, BLAKE3 of the sorted key text lines, property expectations for named items, bounds within tolerance, and the loss summary |
| Reason | What the case exists to prevent |

| Case | Origin | License | State |
|---|---|---|---|
| IFC 2x3, IFC4 spatial structure, properties, quantities, geometry kinds | Generated by the IFC fixture generator in this repository | Apache-2.0 (Arc) | Planned |
| IFC4.3 infrastructure subset | Generated by the same generator, coverage per OQ-27 | Apache-2.0 (Arc) | Planned |
| DXF entities, layers, blocks and handles | Written by the DXF writer of `arc-io-dxf`, round-tripped through the reader | Apache-2.0 (Arc) | Planned |
| DWG entities and handle stability | A file with a recorded permission, because DWG writing arrives in phase 2 | Recorded per file | Blocked on files |
| glTF, GLB, OBJ, STL, PLY, 3MF hierarchy and materials | Generated by the mesh fixture generator | Apache-2.0 (Arc) | Planned |
| Malformed and truncated variants of each generated case | Derived from the generated files by the corpus tool | Apache-2.0 (Arc) | Planned |
| Connector exchange package | Produced by the connector test generator and recorded with its origin | Recorded per file | Phase 5 |
| STEP | — | — | Waiting for `arc-io-step` |

No third-party sample model is committed without a recorded origin and license, and no fixture is
added by copying a model found on the internet. The expectation file, not the model, is the reviewable
artifact: it states what the reader must produce, so a change in counts, keys or bounds is a visible
diff rather than a silently accepted regression.

## Fuzzing

Fuzz targets live with the code they exercise:

| Target | Repository | What it proves |
|---|---|---|
| Each format reader's parse and neutral model | `arc-core`, with its format crate | A hostile file yields a stable error, no panic and no unbounded allocation |
| Neutral model to scene cache mapping | This repository, `review-io` | A hostile or extreme neutral model cannot break the mapping |
| Scene cache decoder | This repository, `review-scene` | Truncated, over-long and mutated caches are rejected with stable errors |
| Item key text parser | This repository, `review-model` | Round trip and rejection of malformed text |

The acceptance criterion "all readers and the cache decoder are fuzzed in CI" therefore splits: the
readers are fuzzed where they are written, and this repository fuzzes the mapping, the decoder and the
key parser. Reporting both halves is required; claiming a reader is fuzzed here would be a false
statement (suite rule 11).

## Requirements and tests

Each item is a behavior required by issue #3 and the test that proves it.

- **RV-FED-001 open a model file.** Conversion reports progress and can be cancelled. *Test:* open a
  fixture, assert progress events, cancel halfway and assert no cache file, no source entry and a
  cancelled state.
- **RV-FED-027 IFC reader.** Spatial structure, element types, property and quantity sets,
  classification references, materials, units and map conversion are mapped. *Test:* one corpus case
  per geometry kind and per schema, asserting item counts, keys, named properties, units and the CRS
  record.
- **RV-FED-028 DWG and DXF reader.** Layers, blocks, handles and frozen layers are mapped. *Test:*
  corpus cases for both formats, asserting the hierarchy from layers and blocks, key stability across
  a round trip, and that entities on a frozen layer are read only when the option asks and start
  hidden.
- **RV-FED-030 mesh and scene readers.** Node hierarchy and materials are mapped. *Test:* one corpus
  case per mesh format, asserting hierarchy, derived keys for unnamed groups and material records.
- **RV-FED-029 STEP reader.** Not testable until `arc-io-step` and `arc-brep` exist in `arc-core`; the
  issue carries the dependency and no partial reader is planned.
- **RV-FED-033 reader options invalidate the cache.** *Test:* change one option of each option class
  and assert a new content key, a new cache and unchanged behavior for every other source.
- **RV-FED-034 unsupported formats.** *Test:* open a file with no reader and assert the format is
  named, the exchange routes are offered and nothing is loaded.
- **RV-FED-035 conversion loss report.** *Test:* convert a fixture with known unsupported content and
  assert one entry per reason and record kind with exact counts, an example item key, a report
  viewable in the application and exportable as JSON and CSV.
- **RV-FED-036 a warm cache parses nothing.** *Test:* open a document with warm caches under an
  instrumented file system and assert no source path is opened and the scene appears within the
  target time of [large models](large-models.md#performance-targets).
- **RV-FED-037 cache management.** *Test:* see [scene cache format](scene-cache-format.md#requirements-and-tests).
- **RV-XCHG-007 loss reports on every export.** *Test:* export the same federation twice, assert a
  report each time and that entries name the review data the target format cannot carry.
- **RV-XCHG-021 proprietary formats through connectors and open formats.** *Test:* attempt a format
  with no published specification and assert no reader is selected and the connector, licensed bridge
  and open-format routes are reported.
- **Mapping determinism.** *Test:* map the same neutral model twice and assert identical item order,
  identical property rows and identical cache bytes.
- **Mapping completeness.** *Test:* for each corpus case assert that every neutral node appears
  exactly once as an item and that every loss entry corresponds to a node or a value that is not in
  the cache.

## Decision points

| Point | Question | Default in force |
|---|---|---|
| D11 | Which options each reader declares, their identifiers, types and ranges, and the reserved set that the mapping may add | Per reader, recorded with its crate |
| D12 | Whether the limits profile is a user-visible setting per source or only a policy per conversion | Policy, recorded in the content key |
| D13 | Whether a contributed DWG corpus file may be committed at all, and under which recorded permission | Not committed until ruled |
| D14 | Whether the mapping may synthesize a geometry reference for an item whose geometry failed, for example a placeholder box | No placeholder; the item has no geometry and an error entry |
