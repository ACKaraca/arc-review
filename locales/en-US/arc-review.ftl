# Messages of the review document and federation model, and of the review commands, in
# English.

arc-review-model-source-invalid = The model source reference or placement is invalid.
arc-review-model-source-corrupt = A stored model source does not match the schema it declares; the reason is in the error details.

arc-review-cmd-document-exists = The document already holds a review document; open the file in a new document.
arc-review-cmd-no-document = The document holds no review document.
arc-review-cmd-source-unknown = The document has no model source with this identifier.
arc-review-cmd-name-invalid = A name, path or Hub field is empty, or the reference is neither a path nor a complete Hub version.
arc-review-cmd-position-invalid = {$position} is not a position of the federation; the first position is 0.
arc-review-cmd-align-invalid = The point pairs cannot be fitted: one to three pairs of finite points are needed, and the points of one side must not all coincide.
arc-review-cmd-align-tolerance = The best fit of the point pairs leaves a residual beyond the tolerance {$tolerance} metres; the residuals are in the error details.
arc-review-cmd-refresh-failed = A source file could not be read; the path and reason are in the error details.
arc-review-cmd-param-invalid = A parameter is outside the range the command accepts; the error details name it.

arc-review-cmd-document-new-label = New review document
arc-review-cmd-document-new-description = Creates the review document root of a new document, with its title, storage mode, project base point and display unit; one undoable step.
arc-review-cmd-source-append-label = Append model source
arc-review-cmd-source-append-description = Adds a file or Hub version as a new model source at the end of the federation, with its assumed unit and the default placement; one undoable step.
arc-review-cmd-source-replace-label = Replace model source
arc-review-cmd-source-replace-description = Swaps a model source's file for another while keeping its identity, placement and position, and clears the recorded content hash; one undoable step.
arc-review-cmd-source-set-enabled-label = Set model source enabled
arc-review-cmd-source-set-enabled-description = Enables or disables a model source; a disabled source stays in the federation but is not loaded or shown. One undoable step.
arc-review-cmd-source-remove-label = Remove model source
arc-review-cmd-source-remove-description = Removes a model source from the federation and deletes its entry; one undoable step.
arc-review-cmd-source-reorder-label = Reorder model source
arc-review-cmd-source-reorder-description = Moves a model source to a position in the federation; the model tree follows the federation order. One undoable step.
arc-review-cmd-source-set-unit-label = Override model source unit
arc-review-cmd-source-set-unit-description = Sets or clears a model source's unit override and rescales its placement; a null unit clears the override. One undoable step.
arc-review-cmd-source-align-label = Align by point pairs
arc-review-cmd-source-align-description = Solves the rigid transform that best fits one to three pairs of corresponding points and applies it to the source's placement; refuses a fit whose residual is beyond the tolerance.
arc-review-cmd-refresh-label = Refresh federation
arc-review-cmd-refresh-description = Compares every linked source's content hash with the recorded one, records the hashes of changed sources and returns the per-source refresh report; one undoable step.
arc-review-cmd-refresh-progress = Refreshing model sources
