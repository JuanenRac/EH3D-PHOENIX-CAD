# 0025: the script language is a list of calls to the history, off by default

Status: accepted; implemented (`script.rs`, `script-run`).

## Context

Record 0015 asked for an optional, sandboxed scripting language and left the language open. A general language (Lua, Python, JavaScript) would bring a library with its own licence and a large surface to keep from reaching files and processes.

## Decision

1. The language is **not a general one**. It is a line by line list of the calls the history already has (`param`, `NAME = op(...)`, `tip`, `suppress`) with a text `repeat` to write many similar lines. There is nothing in it that could reach outside the history, so the sandbox is the absence of the means, not a filter on them.
2. It is written here, with no new dependency (no licence to add to `docs/THIRD_PARTY_NOTICES`).
3. It is **off by default** (`script.enabled = 0`); the command refuses before reading the file. The limits are settings (`script.max_bytes`, `max_steps`, `max_depth`, `max_repeat`) and a script beyond them is `PHOENIX-CAD-075`; a script that is not valid or not allowed is `PHOENIX-CAD-074`.
4. A script only calls `add_parameter` and `add_feature`, so each node is checked like any other; the identifiers are made from the names (a hash), so the same script gives the same file.
5. A test reads the source of the module and fails if it names the file system, the network, a process, the environment, the clock or `unsafe`.

## Consequences

* A script is not a way to run code that came from somewhere else: the worst a hostile script does is ask for a big history, and the limits answer that.
* A person who wants a loop over data or a function needs a further record; nothing of that is promised.
* Record 0015 is now implemented by this one.
