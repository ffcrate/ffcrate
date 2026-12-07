# Save and restore a draft

Save an edited note to a file and read it back after a reload.

## Save, reload and restore {#try-a-round-trip}

Type `Check the east gate` and choose `Save draft`. Reload this page or reset the preview. The editor starts empty. Choose `Restore draft` and check that your note comes back. Choose `Remove draft` to delete the file.

## Keep the draft in the model while editing {#separate-the-editor-and-the-file}

The multiline `Field` displays the model's draft through its `value` property. A change updates the model in memory, and restoring a file replaces that value. When saving, send a copy of the current draft and wait for the host to finish writing before showing success. The example disables edits during file operations so a late restore cannot overwrite anything you just typed.

{{source src/lib.rs#session-view}}

## Choose where to store the file {#choose-the-storage-scope}

The file belongs to this site's origin and browser profile. Use the same address and profile when testing a reload. For a desktop app, put the draft in its data directory with `ffcrate_files::File`. If you change the draft format, store a version so future releases can read the old file. Keep the unlock decision in memory. [File System specification](https://fs.spec.whatwg.org/) · [Files and storage](/libraries/storage-options/)

{{source src/lib.rs#session-file}}

## Check which draft is restored {#test-recovery}

Choose `Restore draft` with no file present. Then save a note, type something else and choose `Restore draft` again. The saved text should replace your unsaved edits. Delete the file and confirm that the next restore finds no draft.
