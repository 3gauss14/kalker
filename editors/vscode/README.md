# Local VS Code integration

Open this directory as an unpackaged extension in an Extension Development Host
(`code --extensionDevelopmentPath=/absolute/path/to/editors/vscode`).
It recognizes `.kalker` and applies a TextMate grammar. No marketplace extension
is published. Copy `tasks.json` into the workspace's `.vscode` directory if you
want to run, check, or evaluate a selection from the task picker. The tasks
launch Kalker as a process, without interpreting the selection as shell code.
Errors appear in the terminal output; there is no language server.
