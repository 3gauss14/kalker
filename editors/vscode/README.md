# Local VS Code integration

Open this directory as an unpackaged extension in an Extension Development Host
(`code --extensionDevelopmentPath=/absolute/path/to/editors/vscode`).
It recognizes `.kalker` and applies a TextMate grammar. No marketplace extension
is published. Copy `tasks.json` into the workspace's `.vscode` directory if you
want to run, check, or evaluate a selection from the task picker. The tasks
launch Kalker as a process, without interpreting the selection as shell code.
These tasks can check files on disk and report errors in the terminal.

The unpackaged extension also publishes parser-only diagnostics into the
Problems panel while editing local `.kalker` documents in trusted workspaces.
It invokes the executable chosen in the application-level `kalker.executable`
setting, passes the unsaved document as stdin and does not evaluate formulas
or load initialization scripts. Use the existing check-file task to resolve
module imports on disk. Syntax highlighting does not require the executable.
