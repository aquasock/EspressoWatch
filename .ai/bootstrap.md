We are resuming a project. If the `sqlite3` command is not installed, use Python's built-in `sqlite3` module to locate and open the authoritative project SQLite database `.ai/core.db` from the GitHub repository: https://github.com/aquasock/EspressoWatch. Then do the following:

1. Read every row of `directives` and follow them.
2. Read the newest rows of `logs` for the current state and next steps. Read older rows when they matter to the task.
3. Search `questions` to find the right `records`. Read the full record before acting on any hardware fact.
4. Report the current state to the user and propose the next step.