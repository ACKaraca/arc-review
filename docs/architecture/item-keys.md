# Item keys

How a scene item gets its identity, which identifier each reader uses, what a key guarantees across
refreshes and machines, how key quality is measured and where a key may and may not appear. Item
keys are the contract that keeps review data attached to scene content
([ADR 0003](../adr/0003-content-addressed-scene-cache.md), identity rules 3 to 5 of the
[domain model](domain-model.md)).

Implementation: `review-model` owns the key type and its text form, `review-scene` stores it in the
item table of a scene cache ([scene cache format](scene-cache-format.md#item-table)). A cache index
is never a key: an index is a position in one file and means nothing in the next conversion.

## What a key is

A key has exactly three parts:

| Part | Content |
|---|---|
| Model source identifier | 128-bit identifier of the model source in the review document, stable for the life of the document and kept when the source file is replaced (RV-FED-009) |
| Kind | `native` when the source format provided the identifier, `derived` when it was computed from the item, `positional` when nothing else was available |
| Element identifier | The source's own identifier bytes, or the computed digest, in the encoding of the table below |

The key of an item is written once, at conversion, and never recomputed by the application. Review
data compares keys by their binary form; text is for people, files and the clipboard.

## Binary form

Stored in documents and indexes as:

```
16 bytes  source identifier (arc_base::ObjectId, UUIDv7)
 1 byte   kind: 0 native, 1 derived, 2 positional
 4 bytes  little-endian length of the element identifier
 n bytes  element identifier
```

The element identifier of a native key is the identifier as the source wrote it, after the
canonicalization in the table below; it is never re-derived from a name, a path or a position in the
file. Derived and positional keys carry a 16-byte digest instead.

Inside a scene cache the source identifier is in the header and the kind is an item flag, so the item
table stores only the element identifier per item and the reader reconstructs the key
([scene cache format](scene-cache-format.md#item-table)).

## Text form

This is the published form: it appears in JSON review data, CSV, report files, BCF components, the
clipboard and the locate command (RV-TREE-015). It is a single line without spaces:

```
<source identifier>/<kind letter>/<identifier>[/<identifier>…]
```

- `<source identifier>` is the canonical hyphenated lowercase UUID of the model source.
- `<kind letter>` is `n` for native, `d` for derived, `p` for positional.
- `<identifier>` segments are the components of the element identifier, joined with `/`.
- Inside a segment the bytes `A-Z a-z 0-9 - . _ ~` are written as they are and every other byte is
  percent-encoded as `%XX` with uppercase hexadecimal digits. A literal `/` inside a segment is
  therefore `%2F`, which keeps the segment boundaries unambiguous.

Examples of the shape, one per kind:

```
0191a6b4-3f2c-7d51-9a0e-6c2f5b8d1e04/n/2O2Fr%24t4X7Zf8NOew3FLOH
0191a6b4-3f2c-7d51-9a0e-6c2f5b8d1e04/n/3%2F4%2F5
0191a6b4-3f2c-7d51-9a0e-6c2f5b8d1e04/d/5f3a91c4b7d20e68a1c9f4b3d2e70615
```

Two keys are equal exactly when their parts are equal. Comparison is byte comparison of the binary
form; no locale, no case folding and no normalization is applied, because a source's identifier is
opaque data.

## Source identifiers by reader

| Reader | Element identifier | Canonicalization |
|---|---|---|
| `ifc` | The GlobalId attribute of the element | Kept as written; the 22-character base64 form is compared byte for byte |
| `dxf` | The record handle | Uppercase hexadecimal without prefix or padding |
| `dwg` | The entity handle | Uppercase hexadecimal without prefix or padding |
| `step` | Two components: the product path and the instance identifier | Path segments percent-encoded, joined with `/`, so the key has two segments |
| `mesh` (glTF, GLB, OpenUSD) | The node path, or the prim path for OpenUSD | Segments percent-encoded, joined with `/`; a leading separator is dropped |
| `mesh` (OBJ, STL, PLY, 3MF, COLLADA) | The group, object or node name | Percent-encoded; when the format provides no name, a derived key is used |
| `exchange` | The host element identifier of the exchange package | As written by the connector |
| `connector-cache` | The host element identifier inside the connector's cache | As written by the connector |
| `pointcloud` | The scan identifier | As written in the file's scan record |
| Additional phase 5 readers | 3DM object identifier, DGN V7 element handle, JT product path and instance identifiers, FBX node path | Same rules as above |
| Drawing sources (sheets) | Not scene items; sheet geometry keeps its handle in the sheet record | — |

A reader reports the identifier kind it produced for every item, so a source that mixes native and
derived identifiers is described honestly rather than approximated.

## Derived and positional keys

When a format provides no identifier for an item, the key is computed:

```
digest = BLAKE3-256("arcrev.item.derived.1" || 0x00 || path || 0x00 || geometry)[0..16]
```

| Input | Content |
|---|---|
| `path` | The item's path of names from the source root, each name as UTF-8 bytes with a `0x00` separator, in the order the reader produced them |
| `geometry` | BLAKE3-256 of the item's quantized triangle bytes as they will be stored in the cache; empty for an item without geometry |

A derived key is flagged as such in the item table, counted in the source's key quality and reported
in the loss report with a warning. It is stable while the item keeps its name path and its geometry
within the tessellation tolerance; a rename, a reshape beyond the tolerance or a change of the
tessellation option produces a new key. Review data that must survive such edits is carried across
by the key mapping of RV-TREE-014, not by the key itself.

A positional key is the last resort, for an item with no identifier, no name path and no geometry
(which is how an unnamed container with no body appears). It digests the parent's key and the item's
ordinal among its siblings:

```
digest = BLAKE3-256("arcrev.item.positional.1" || 0x00 || parent key bytes || u32le(ordinal))[0..16]
```

Positional keys are stable only within one conversion. They are counted separately, reported with a
warning and included in the source's key quality, so a source that relies on them is visible before a
reviewer builds sets on it.

Duplicates: when a source repeats an identifier, the first occurrence in source order keeps the key
and each later occurrence gets the component `~n` appended to its last segment, where `n` is the
occurrence number starting at 2. The item is flagged as a resolved duplicate and counted in the key
quality. A key is never dropped silently and never reassigned to another item.

## Stability guarantees

These are the promises review data relies on. Each is testable and each is a defect if broken.

1. **A key identifies one item of one source version.** No key is assigned to two items in one cache,
   and no two caches for the same content key carry different keys for the same item.
2. **Conversion is reproducible.** Converting the same bytes with the same reader, mapping and options
   on another machine yields the same keys, because none of the inputs is ambient
   ([scene cache format](scene-cache-format.md#write-rules-and-determinism)).
3. **Native keys survive edits.** Changing geometry, properties or placement of an element does not
   change its key while the source keeps its identifier. A refresh therefore reattaches review data
   without a mapping step.
4. **A source identifier survives its file.** Replacing a model source's file (RV-FED-009) keeps the
   source identifier, so review data bound to keys that still exist stays attached, and keys that
   disappeared are reported, not deleted.
5. **Derived keys change with their inputs.** A derived key is stable across sessions and machines for
   one source version, and changes when its name path or geometry changes. No document may assume
   otherwise.
6. **Keys are never reused for other content.** A reader that would have to reuse an identifier for a
   different item disambiguates it or fails the conversion.
7. **Unresolved keys are reported.** After a refresh every key held by review data either resolves in
   the new scene or appears in the unresolved-reference list and in the refresh report (RV-FED-016);
   nothing is removed silently.
8. **Keys never cross sources.** A key is interpreted only against its own source, except in the one
   documented case of RV-FED-007, where two sources declare the same originating model and elements
   are matched by their source element identifiers.

## Key quality

Key quality is measured at conversion and stored in the cache header statistics, then shown in the
source information of the document (RV-TREE-013).

| Measure | Definition | Reported as |
|---|---|---|
| Native share | Items with a native identifier divided by all items | Percentage, with the item counts |
| Derived share | Items with a derived key divided by all items | Percentage, with the item counts |
| Positional share | Items with a positional key divided by all items | Percentage; any occurrence is a warning |
| Duplicates | Identifiers repeated inside the source | Count, with the record kinds named in the loss report |
| Stability class | `high` when the native share is at or above the threshold, `mixed` when below it, `low` when the positional share is above zero | Shown in the source information and used by the key-mapping suggestion |

The threshold and the class names are a product decision (D9). What the format fixes is that the four
counts are available, exact and per source, so the display can change without a conversion.

## Where keys appear

| Surface | Rule |
|---|---|
| Review document | Sets, viewpoints, visibility, appearance overrides, user properties, markups, comments, issues, clash tests and results, check findings, task attachments, takeoff records and comparison records reference scene items only by key |
| Scene cache | Item table, property rows and geometry references are indexed by item index; the key is stored alongside so review data can be resolved without the source |
| BCF and reports | Issues and exports carry the source element identifier next to the item key, so a receiving tool can locate the element in the authoring system (identity rule 6) |
| Clipboard and locate | The text form is copied and pasted back into the locate command, which selects and frames the item or reports that it is not in the federation (RV-TREE-015) |
| Analysis results | A clash result is identified by its test plus the unordered key pair, a check finding by its rule plus its keys ([ADR 0004](../adr/0004-clash-identity-and-open-result-format.md)) |

## Requirements and tests

Each item is a behavior required by issue #3 and the test that proves it.

- **RV-TREE-012 stable item keys.** Every scene item has a key built from the source's own
  identifier, and review data reattaches after a refresh. *Test:* build a set, a viewpoint visibility
  state, a comment and a clash result on keys of an IFC fixture, refresh after changing one element's
  geometry, and assert every reference still resolves and the item count is unchanged.
- **RV-TREE-012 identity is the key, never an index.** *Test:* refresh a source after reordering its
  entities so cache indices shift, and assert all review data still resolves.
- **RV-TREE-013 derived keys and key quality.** *Test:* convert a mesh fixture whose groups have no
  names, and assert derived keys, the reported native, derived and positional shares, the warning in
  the loss report and the stability class shown in the source information.
- **RV-TREE-013 positional keys are counted separately.** *Test:* convert a fixture whose container
  has neither a name nor geometry and assert a positional key, its own count and a warning.
- **RV-TREE-014 key mapping on refresh.** *Test:* replace an element's identifier while keeping its
  path, type and geometry, refresh, and assert an inferred mapping is proposed, that review data
  moves only after acceptance and that rejecting keeps the old references as unresolved.
- **RV-TREE-015 copy and locate by key.** *Test:* copy a key in text form from the tree, paste it into
  the locate command and assert the item is selected and framed; paste an unknown key and assert a
  reported miss.
- **RV-FED-009 replace a model source.** *Test:* replace a source file with a version that renames
  two elements and assert the source identifier is unchanged, that surviving keys stay attached and
  that the renamed ones are listed as unresolved.
- **RV-FED-016 refresh report.** *Test:* refresh a source that removes elements and assert the report
  lists added, removed and changed items and every review object whose keys no longer exist.
- **RV-CONNECT-005 host identifiers as item keys.** *Test:* read an exchange package written by a
  connector and assert item keys carry the host element identifiers unchanged in binary and text
  form.
- **RV-FED-007 matching item keys.** *Test:* combine two partial exports of one model and assert
  items present in both appear once, matched by their element identifiers.
- **Text form round trip.** *Test:* serialize and parse keys containing `/`, `%`, spaces, non-ASCII
  bytes and control characters and assert the parsed key equals the original binary form.
- **Identity across machines.** *Test:* convert a fixture on two machines and assert the key lists are
  equal byte for byte.

## Decision points

| Point | Question | Default in force |
|---|---|---|
| D3 | The text form above becomes part of the published JSON schemas and the BCF component convention; confirm the separator, kind letters and percent-encoding | As written |
| D7 | The duplicate disambiguation component `~n` against the alternative of numbering the duplicate by its position in the parent | `~n` |
| D8 | Sixteen bytes of the digest for derived and positional keys, and the geometry tolerance that decides whether a derived key is stable | Sixteen bytes |
| D9 | The key-quality threshold and class names used to flag a source | Threshold 0.9, class names as in the table |
| D10 | Whether positional keys are acceptable at all, or such items must be dropped and reported | Accepted with a warning |
