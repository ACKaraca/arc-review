# Scene cache format

The byte-level layout of a scene cache: the paged container, its header, the item table and
property store, the paged geometry and hierarchy sections, the write rules that make equal content
keys produce equal bytes, the reader's validation rules and the compatibility policy. It also holds
the **content key formula in one place**: every other document refers to this section instead of
restating it.

A scene cache is derived data and is never a document: it can be deleted and rebuilt
([ADR 0003](../adr/0003-content-addressed-scene-cache.md)). What the cache is for, how it is
streamed and how it is budgeted belongs to [large models](large-models.md); which reader produces
it and how the loss report reaches the user belongs to [reader pipeline](reader-pipeline.md); the
keys inside it belong to [item keys](item-keys.md).

Format owner: `review-scene`. Writers: `review-io` (conversion) and the connector bridge. Readers:
`review-scene` and the analysis readers.

## Status of this specification

This is the first written form of the format and is proposed with issue #3. The format is a public
contract for Arc Hub, the browser bundle and packaged review documents, so a change to it is a
decision the maintainer rules on (suite rule 12). The points that need a ruling are collected under
[decision points](#decision-points); everything else is normative and written so that an
implementation can be checked against it. Until a point is ruled, the stated default is in force and
must not be changed silently.

## Container

One scene cache is one file per converted model source, named after its content key and holding the
conversion output of exactly one source:

```
<content key, 64 lowercase hex digits>.arcsc
```

A cache file is a sequence of **pages**. A page is the unit of storage, addressing, integrity
checking and transfer:

- A page is a contiguous byte range that can be read, verified and transferred on its own, so disk,
  a packaged document and an HTTP range request serve the same page.
- Page 0 is the header page and is the only page whose position is fixed.
- Every other page belongs to exactly one section. Pages of a section are not necessarily
  contiguous; the page directory is the map.
- The compressed size target of a page is 262,144 bytes. The writer fills pages in the fixed section
  order of the [write rules](#write-rules-and-determinism) and starts a new page when the next
  record would exceed the target. The target is a constant of this format, not a tuning knob: a
  cache written with a different target is a different cache.
- No page is written that a reader could reach by a shorter path: there is no trailer, no free list
  and no padding beyond alignment inside a page.

### Page encoding

| Encoding | Code | Meaning |
|---|---|---|
| Raw | 0 | Page bytes stored as they are |
| Zstd | 1 | Page bytes compressed with zstd at the level fixed for this format minor (level 3 for major 1) |

Compression happens per page and is deterministic: one thread, one level, no dictionary from a
previous run. A page that does not shrink is stored raw, so the encoder choice is part of the byte
contract.

### Page directory

The page directory is an array of fixed 52-byte entries, one per page including page 0, ordered by
offset ascending and stored in page 0:

| Field | Size | Content |
|---|---|---|
| Offset | 8 | Byte offset from the start of the file (u64 LE) |
| Compressed length | 4 | Bytes stored in the file (u32 LE) |
| Uncompressed length | 4 | Bytes after decoding (u32 LE) |
| Encoding | 1 | 0 raw, 1 zstd |
| Reserved | 3 | Zero |
| Page hash | 32 | BLAKE3-256 of the **uncompressed** page bytes |

Page hashes are integrity and addressing data: a reader verifies the hash after decoding and before
it uses any field of the page, and two identical pages of one file may share one stored copy only if
the directory lists both offsets (deduplication is a writer option, not a requirement).

## Header page

Page 0 has a fixed 40-byte prefix, a variable region of length-prefixed fields and two tables.

### Fixed prefix

| Offset | Size | Field | Content |
|---|---|---|---|
| 0 | 4 | Magic | `ARCS` |
| 4 | 2 | Format major | 1 for this document (u16 LE) |
| 6 | 2 | Format minor | Additive revisions (u16 LE) |
| 8 | 4 | Flags | Bit 0: content key verified against a rebuild; bit 1: writer is a connector; other bits zero |
| 12 | 4 | Page count | Number of pages, including page 0 |
| 16 | 4 | Page target | 262,144 |
| 20 | 4 | Section table offset | From the start of page 0 |
| 24 | 4 | Section count | |
| 28 | 4 | Directory offset | From the start of page 0 |
| 32 | 8 | Reserved | Zero |

### Variable region

Fields appear in this order. Each field is `u32le length` followed by exactly that many bytes.

| Order | Field | Content |
|---|---|---|
| 1 | Content key | 32 bytes, the value of the [content key formula](#content-key) |
| 2 | Source content hash | 32 bytes, BLAKE3-256 of the source bytes as read |
| 3 | Reader identifier | UTF-8 short name of the format reader: `ifc`, `dxf`, `dwg`, `step`, `mesh`, `exchange`, `connector-cache` |
| 4 | Conversion version | 12 bytes: format reader, mapping and cache builder versions as three u32 LE triples, in that order |
| 5 | Canonical options | The normalized reader options of [reader pipeline](reader-pipeline.md#reader-options), byte for byte as hashed |
| 6 | Source unit | u32 code of the unit declared by the source, or `0xFFFFFFFF` when it was assumed |
| 7 | Source format version | UTF-8, the version string the reader reported (for example a schema identifier), empty when the format has none |
| 8 | Origin | 24 bytes: f64 LE source-local origin of the bounds and cluster origins (x, y, z) |
| 9 | Bounds | 6 × f64 LE, world bounds in the source's own units, absolute |
| 10 | Statistics | Nine u64 LE: items, instances, unique meshes, triangles, lines, points, property rows, property values, text bytes |
| 11 | Key quality | Four u64 LE: items with a native identifier, derived keys, positional keys, duplicate identifiers resolved |
| 12 | Loss summary | Five u64 LE: mapped, approximated, preserved, dropped, failed occurrences reported by the conversion |

The header carries **no** source path, display name, user name, machine name, date or locale. Those
belong to the review document, and writing any of them here would make two machines produce
different bytes for the same content.

### Section table

One 24-byte entry per section, ordered by section identifier:

| Field | Size | Content |
|---|---|---|
| Section identifier | 4 | See the table below |
| First page | 4 | Index into the page directory |
| Page count | 4 | Pages of this section, not necessarily contiguous |
| Record count | 8 | Logical records in the section (u64 LE, meaning per section below) |
| Flags | 4 | Bit 0: required. A reader that does not know a required section must not use the cache |

| Identifier | Section | Records | Required |
|---|---|---|---|
| 1 | Item table | Items | Yes |
| 2 | Item key blob | Bytes | Yes |
| 3 | Name and text dictionary | Strings | Yes |
| 4 | Property set table | Property sets | Yes |
| 5 | Property column table | Property columns | Yes |
| 6 | Property row index | Rows | Yes |
| 7 | Geometry clusters | Clusters | No |
| 8 | Level-of-detail chain | Cluster groups | No |
| 9 | Instances | Instances | No |
| 10 | Spatial hierarchy | Nodes | Yes |
| 11 | Lines | Segments | No |
| 12 | Points | Points | No |
| 13 | Text | Labels | No |
| 14 | Point octree | Nodes | No |
| 15 | Metadata | One record: units, CRS record, map conversion, declared authoring system |
| 16 | Datum | Grids and levels | No |
| 17 | Materials | Materials | No |

An unknown section identifier is skipped when it is not required, which is how a minor revision adds
data without breaking older readers.

## Item table

The item table is columnar: one array per attribute, indexed by item index. Page headers repeat the
validated bounds so a page can be used alone.

Each item-table page begins with `first index u32`, `count u32`, then these fixed column offsets.
Columns are arrays of `count` entries, little-endian, in item index order:

| Column | Size per item | Content |
|---|---|---|
| Parent | 4 | Index of the parent item, `0xFFFFFFFF` for the single root |
| Kind | 1 | 0 source root, 1 container, 2 object, 3 geometry-only item, 4 datum, 5 annotation |
| Flags | 1 | Bit 0 derived key, bit 1 positional key, bit 2 duplicate identifier resolved, bit 3 hidden by a source layer state, bit 4 has instance geometry, bit 5 has a property row, bit 6 is a section of a composite object |
| Key offset | 4 | Offset into the key blob |
| Key length | 4 | Bytes of the element identifier in the key blob |
| Bounds minimum | 12 | Three f32 LE, relative to the header origin |
| Bounds maximum | 12 | Three f32 LE, relative to the header origin |
| Geometry reference | 4 | Cluster group or instance index, `0xFFFFFFFF` for none |
| Property row start | 4 | First row in the property row index |
| Property row count | 2 | Rows of this item |
| Material | 2 | Index into the materials section, `0xFFFF` for none |
| Name offset | 4 | Offset into the name dictionary |
| Name length | 4 | Bytes of the name |

Rules the reader enforces before the table is usable:

1. Item 0 is the source root, its parent is `0xFFFFFFFF` and every other parent index is smaller
   than its own index, so the hierarchy is a forest of one root and cannot contain a cycle.
2. Every key, name and property offset and length lies inside its section, and every referenced
   section exists.
3. `first index + count` equals the next page's `first index`, pages cover `0 .. item count` without
   a gap and in ascending order.
4. Bounds are ordered per axis and, after adding the origin, finite; a non-finite bound fails the
   cache instead of reaching the scene.
5. An item whose key length is zero is rejected: an item without an identity cannot be referenced.

The bounds are stored as f32 relative to a per-cache f64 origin. That keeps the item table at 58
bytes per item and still measures to a millimetre at ten kilometres; absolute world coordinates stay
f64 in the header, in instances and in cluster origins.

## Property store

Source property sets live in the cache. User properties, external link columns and computed
properties are document overlays and never appear here ([domain model](domain-model.md)).

| Section | Layout |
|---|---|
| Name and text dictionary | `u32` count, then `count` entries of `u32` offset into a UTF-8 blob, then the blob. Entries are sorted by bytes, unique, and offsets are ascending, so lookup is a binary search. Property-set names, property names, text values and item names share the dictionary |
| Property set table | `u16` set count, then per set: name offset, origin byte (0 source, 1 computed by the reader), first row, row count, column count, then the column identifiers |
| Property column table | `u32` column count, then per column: name offset, type byte, unit code (`u16`), value encoding byte, first page of the column's values |
| Property row index | `u32` row count, then per row in ascending order: item index `u32`, set identifier `u16`, row-within-set `u32` |

Property types and their value encodings:

| Type | Code | Values |
|---|---|---|
| Text | 0 | `u32` dictionary offset per row |
| Integer | 1 | `i64` LE per row |
| Real | 2 | `f64` LE per row |
| Boolean | 3 | One byte per row, 0 or 1 |
| Date | 4 | `i64` LE seconds since the Unix epoch, UTC, and `u32` offset seconds for a stated zone |
| Quantity | 5 | `f64` LE value and the unit code in the column table |
| Identifier | 6 | `u32` dictionary offset per row |
| URI | 7 | `u32` dictionary offset per row |

Every column carries a null bitmap of `ceil(rows / 8)` bytes, so a property that exists on some items
only is stored once, densely, and absence is explicit rather than a sentinel value. Values are never
coerced between types: a source value that cannot be expressed is reported in the loss report
([reader pipeline](reader-pipeline.md#loss-report)) instead of being stored as text.

## Geometry, instances and hierarchy sections

These sections are specified here only far enough to fix their bytes; their purpose, cluster size,
level-of-detail selection and memory behaviour are described in [large models](large-models.md).

| Section | Layout |
|---|---|
| Geometry clusters | Cluster header: f64 origin (24 bytes), triangle count, vertex count, quantization step, flags. Then quantized positions as `i16` triples relative to the origin scaled by the step, normals as octahedral `i16` pairs, texture coordinates as `i16` pairs, and indices as `u16` for clusters of up to 65,535 vertices. A cluster holds at most 128 triangles |
| Level-of-detail chain | Per cluster group: group identifier, parent group identifier, child list, geometric error `f32`, cluster list, so selection can choose a level by error without reading geometry |
| Instances | Per instance: item index, cluster group identifier, translation f64 × 3, rotation quaternion f32 × 4, scale f32, material index |
| Spatial hierarchy | Per node: bounds as f32 relative to the header origin, child count, first child, item range or cluster list and an error `f32`. Nodes are stored breadth first, so reading the first pages yields the top of the tree |
| Lines, points, text | Per record: primitive data (endpoints as f32 relative to the origin, or position plus size), color, layer identifier, item index |
| Materials | Per material: name offset, base color, transparency, metallic and roughness factors, texture reference where the format provides one |
| Datum | Grid lines and levels: name offset, level elevation as f64, grid line endpoints, item index, so RV-TREE-011 reads them from the cache |

A mesh is deduplicated by the BLAKE3-256 hash of its quantized bytes: identical meshes are stored
once, and the mapping from instance to cluster group is what repeats. Deduplication is the only place
where the writer may reorder records, and it reorders by first occurrence, never by hash order, so
the result stays deterministic.

## Content key

The content key identifies a conversion. Two files with equal keys must contain equal bytes, and a
review document stores keys rather than paths ([ADR 0003](../adr/0003-content-addressed-scene-cache.md)).
This section is the single definition of the formula; other documents point here.

```
key = BLAKE3-256(
        0x00 || "arcrev.scene-cache.key.1" || 0x00
     || lp(source_content_hash)              // 32 bytes, BLAKE3-256 of the source bytes
     || lp(reader_identifier)                // UTF-8, as in the header
     || u32le(reader_major) || u32le(reader_minor) || u32le(reader_patch)
     || u32le(mapping_major) || u32le(mapping_minor) || u32le(mapping_patch)
     || u32le(cache_format_major)
     || lp(canonical_options)                // the byte string hashed, not a second hash
     || u32le(limits_profile)                // 0 constrained, 1 standard, 2 generous
     || lp(pipeline_version)                 // UTF-8, the version of the conversion driver
     )
```

where `lp(x)` is `u32le(len(x))` followed by `x`, and the key is written as 64 lowercase hex digits
wherever it appears as text.

| Input | Source | Null value |
|---|---|---|
| Source content hash | BLAKE3-256 of the source file bytes, or of the bytes of the Hub version | Never null: a source without bytes cannot be converted |
| Reader identifier and version | The `arc-io-*` crate that parsed the format | A cache produced by a connector names `connector-cache` |
| Mapping version | The version of the `review-io` mapping used | |
| Cache format major | This format's major version, because a layout change changes the bytes | Never null |
| Canonical options | The normalized options of [reader pipeline](reader-pipeline.md#reader-options) | An empty byte string when the reader declares no options |
| Limits profile | The profile the conversion ran under, because it decides truncation and therefore bytes | |
| Pipeline version | The version of the driver that orchestrated the conversion | |

The reader identity is deliberately three parts: a format reader, a mapping and a driver. ADR 0003
names "reader identifier and version, and the normalized reader options" and the pipeline realizes
that as these fields, because a mapping change and a format-reader change both change the bytes
produced from identical input. The additional fields are recorded as decision point D2.

Consequences the implementation must honour:

1. **Equality means equality of bytes.** A cache whose key matches is used as it is, without reading
   the source (RV-FED-036) and without a rebuild.
2. **A rebuild produces the same key.** Deleting a cache and converting the same source again yields
   the same key and identical bytes, which is what makes a shared cache and a Hub store safe.
3. **A changed input changes the key.** Source bytes, reader version, mapping version, one option, or
   the limits profile each change the key, so a reader fix invalidates affected caches without a
   migration step (RV-FED-033).
4. **A key never describes two contents.** A writer that cannot reproduce a cache from its inputs
   must not reuse a key; it fails the conversion instead.

The source hash is BLAKE3-256, the digest already used for assets, payloads and save verification in
the document package, so one hash implementation serves the whole engine.

## Write rules and determinism

The acceptance criterion "equal content keys produce byte-identical caches on two machines" is a
property of the writer, not of the reader, and these rules are what make it true:

1. **Fixed order.** Sections are written in identifier order, items in preorder of the source
   hierarchy, property sets and columns in source order, dictionary entries sorted by bytes and rows
   sorted by item index. No collection is iterated in hash order.
2. **No ambient data.** No path, display name, user, machine, locale, time, process identifier or
   random value reaches any page.
3. **Canonical text.** Names and values are stored as UTF-8; text that the source declares in another
   encoding is transcoded once, at the boundary, with the replacement policy recorded in the loss
   report.
4. **Fixed arithmetic.** Quantization steps, rounding (half to even) and the accumulation order of
   triangle statistics are fixed per format major, so a second run and a second architecture agree.
5. **Deterministic compression.** zstd level 3, one thread, no dictionary, no checksum flag inside the
   frame that depends on build configuration.
6. **Deterministic page fill.** Pages close on a documented rule, never on a buffer that happened to
   be full, and a page is never padded with uninitialized bytes.
7. **Deterministic failure.** A conversion that exceeds the limits profile writes no cache at all
   rather than a truncated one.

Two machines with the same source bytes, the same conversion version and the same options must
produce the same file hash. This is checked on x86_64 and aarch64 in CI, not only on one developer
machine.

## Read rules

Every cache is hostile input, whether it came from a colleague, a Hub version or a connector:

1. Verify the page hash before decoding a page, and the magic, version and directory bounds before
   any page is used.
2. Check every offset, length and count against the section it belongs to and against the limits
   profile; reject a page whose decoded size exceeds the length declared in the directory and a
   compression ratio beyond the profile.
3. Reject a cache whose format major is greater than the reader's, and read every lower major or
   rebuild it (ADR 0003 rule 6); never attempt a partial interpretation of an unknown major.
4. Treat a missing required section, a directory entry pointing outside the file and a hash mismatch
   as a corrupt cache: report it as a rebuild cause and convert the source again. A corrupt cache
   never fails an open (RV-FED-002).
5. Hold no `unwrap`, `expect`, `panic!` or unbounded allocation on any of these paths (suite rule 6).
6. The decoder is a fuzz target: the corpus holds valid caches and mutated truncations of them.

## Cache directory and eviction

The cache directory is a location, not part of the format.

- A cache is a file named after its key; the key is the only name, so two documents share one file
  and a rename never happens.
- Reuse and eviction need a last-use record, which is kept in a **sidecar index file** in the cache
  directory, never inside a cache file, because a timestamp inside the file would break byte identity
  across machines.
- Eviction deletes whole cache files, least recently used first, when the directory exceeds its size
  limit (RV-FED-037). A file left by an interrupted conversion keeps its temporary suffix, is never
  read as a cache, and is removed at the next start or by eviction.
- A cache file is written under a temporary name in the same directory and renamed after its last
  page is flushed, so a reader never sees a half-written cache under a valid key. A file whose
  directory no longer matches its length is treated as corrupt and rebuilt, never repaired in place.

## Versioning

| Change | What to do |
|---|---|
| Add a section, add a column, add a header field with a default | Increment the format minor; older readers skip what they do not know; the content key does not change |
| Change a layout, a type width, a page target, the encoding codes | Increment the format major; the content key changes because the format major is an input; older caches are rebuilt, never migrated in place |
| Change an algorithm that affects bytes (quantization, deduplication) | Increment the format major or the mapping version, whichever owns the algorithm |
| Fix a reader bug that changes output | Increment the reader version and let the content key invalidate the caches |

A reader reads every older major version or rebuilds it; the application never refuses to open a
document because a cache is old (ADR 0003 rule 6).

## Requirements and tests

Each item is a behavior required by issue #3 and the test that proves it.

- **RV-FED-036 cache reuse.** A source whose content key matches an existing cache loads from that
  cache without reading the source. *Test:* convert a fixture, record every open of the source path
  with an instrumented file system, open a document referring to the source and assert the cache
  loads, the source is never opened and its bytes are unchanged.
- **RV-FED-036 one cache per content.** Two documents referring to the same source bytes under
  different paths share one cache file and one key. *Test:* build both documents and assert a single
  file in the cache directory and equal keys in both documents.
- **RV-FED-036 conversion is idempotent.** *Test:* convert the same source twice into fresh
  directories and assert one file, equal file hashes and no rewrite of the first file.
- **RV-FED-033 an option change invalidates the cache.** *Test:* convert with the default
  tessellation tolerance, convert again with another tolerance, and assert two keys and two files,
  and that the first document still opens from the first cache.
- **RV-FED-037 size limit and least-recently-used eviction.** *Test:* fill the cache directory past
  its limit with synthetic sources and assert the total returns under the limit, that the evicted
  keys are the least recently used and that a cleared cache is rebuilt on next open.
- **RV-FED-037 interrupted conversion.** *Test:* kill a conversion after its first page and assert
  the partial file is never mistaken for a cache, is evicted first and does not count toward cached
  size permanently.
- **RV-FED-002 old and corrupt caches never block an open.** *Test:* feed a cache with a bumped
  major version, a mutated page hash, a truncated last page and a directory offset outside the file,
  and assert the document still opens, the source is reconverted and the reason is reported.
- **RV-FED-035 loss counts agree with the document.** *Test:* convert a fixture with known
  unsupported content and assert the header loss summary equals the stored report summary.
- **Byte identity across machines (ADR 0003).** *Test:* convert the same corpus source on x86_64 and
  aarch64 with identical versions and options and assert equal content keys and equal file hashes.
- **Hostile input.** *Test:* fuzz the decoder with truncated, over-long and mutated caches and assert
  stable errors only, no panic and no allocation beyond the limits profile.
- **Hierarchy validity.** *Test:* load caches whose item tables contain a forward parent, a cycle,
  two roots, a zero-length key and non-finite bounds, and assert each is rejected with its own error
  code.

## Decision points

The maintainer rules on these; each has a default in force until then.

| Point | Question | Default in force |
|---|---|---|
| D1 | Confirm BLAKE3-256 for source hashes, page hashes and keys, matching its use for assets and payloads in the document package | BLAKE3-256 |
| D2 | Confirm the content key inputs beyond ADR 0003's three: mapping version, cache format major, limits profile and pipeline version; amend ADR 0003's wording or drop the fields | Fields included |
| D3 | Item key text form, which becomes part of the published JSON schemas; see [item keys](item-keys.md#text-form) | Form defined there |
| D4 | Item bounds as f32 relative to a per-cache origin instead of f64 absolute (58 bytes per item, millimetre precision at ten kilometres) | f32 relative |
| D5 | Page target of 256 KiB and section order fixed per major | As written |
| D6 | Whether a cache may embed the loss report itself so a packaged document carries it without the document record | Not embedded |
