# The script language

A script is a plain text file that writes a history of features (`docs/HISTORY.md`). It is optional and **off by default**: the setting `script.enabled` is 0 in the shipped settings, and `script-run` refuses with `PHOENIX-CAD-074` (and does not even read the file) until a person turns it on in their own settings file. The decision is record 0025 (it builds on record 0015).

## What it is

The language has no loops over data, no functions, no variables other than the names of the nodes and no way to reach anything outside the history. It is a line by line way to call the operations of the history, nothing else. Its code is `script.rs`, written for this program with no outside library.

```
# a plate with a hole
param wall = 4 mm
base = box(0 mm, 0 mm, 0 mm, 40 mm, 30 mm, 10 mm)
hole = box(5 mm, 5 mm, -1 mm, wall, wall, 12 mm)
cut = difference(base, hole)
tip cut

repeat 3 as i
  post{i} = box({i} * 10 mm, 0 mm, 0 mm, wall, wall, 5 mm)
end
```

| Line | Meaning |
|---|---|
| `# text` | a comment |
| `param NAME = EXPRESSION` | a parameter of the history; the expression is the one of `docs/EXPRESSIONS.md` |
| `NAME = op(inputs..., values...)` | a feature: the operation (`box`, `move`, `array`, `union`, `difference`, `intersection`, `mirror`, `rotate`, `grow`, `shrink`, `shell`, `turn`, `thread`), then the names of the nodes it takes, then its values in the order of the keys of the operation |
| `tip NAME` | the node that is the result |
| `suppress NAME` | the node is left out of the build |
| `repeat N as VAR` ... `end` | the lines in between are written N times with `{VAR}` replaced by 1, 2, ... N (a text replacement; loops may be nested up to `script.max_depth`) |

The words `param`, `tip`, `suppress`, `repeat`, `end` and `as` belong to the language and cannot be names.

## The sandbox

* The module has no access to files, network, processes, the clock or the environment: a test reads the source of the module and fails if it names any of them.
* It only calls `FeatureDag::add_parameter` and `add_feature`, so every node is checked as any other node and a node that cannot be built fails alone with its own code (`PHOENIX-CAD-052`).
* The identifiers of the nodes are made from their names, so the same script gives the same history byte for byte.
* Limits (settings, section `[script]`): `max_bytes` (65536), `max_steps` (20000 lines run, loops counted), `max_depth` (4), `max_repeat` (1000). Beyond them the answer is `PHOENIX-CAD-075`; a script that is not valid is `PHOENIX-CAD-074` with the line.

## The command

`script-run SCRIPT [--out PROJECT] [--text] [--overwrite] [--config FILE] [--lang CODE]` runs the script, builds the history and prints one row for each node (or a summary with `--text`). With `--out` the history is written as a project file that the other commands read (`history-check`, `history --stl`...); a file that is there is kept unless `--overwrite` is given.

The exit code follows the codes of the suite: 0 when every node is built, 1 when the history is written but a node fails or when the command could not run (the language is off, the script is not valid, a limit), 2 when the command line was used wrongly (an unknown option, or something the command needs that is missing).

The text of the messages is in the eight languages (written without a native review). In the window the form is in the family History.

## Not done

* No imports, no user functions and no reading of data files: they would reach outside the history.
* The window has no editor for scripts; the command line is the way in.
