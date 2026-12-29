# Compare dictation on synthetic text

The `dictation` example runs cleanup and selection edits only. Use invented text, names and screen hints. A live run sends these to the configured provider through the same Windows transport as the app. It never records audio or inspects the desktop. The JSON output includes model responses. Keep it outside version control.

The input is an array. Use a style label or enum name and a display name for the target app. Optional fields include `terms` (an array of spellings), `single_line`, `strength`, `instructions` and `spoken_lists`. Supply `wish` and `selection` together for Edit.

```json
[
  {"id":"a","style":"Coding","target":"Claude","terms":["draftView"],"said":"Please check draft view on Friday."},
  {"id":"b","target":"Writer","wish":"Make it shorter.","selection":"I would like you to call the office on Friday."}
]
```

## Build the comparison

Run from the repository root in Git Bash. This requires the history of commit `0c915ad`. The preparation script copies only the earlier cleanup modules into the ignored target directory. The only source adjustment lets Rust compile the old style matches. Concise coding maps to Coding on that side. Rebuild after changing the checks. For a new-only run a normal `cargo build --locked -p voice --example dictation` is enough.

```sh
bash scripts/dictation-baseline.sh
cargo rustc --locked -p voice --example dictation -- --cfg dictation_083
```

## Run and replay

Only run live with permission to spend. Use a fresh results filename and the same ledger for all live runs sharing the budget. The example uses only `deepseek/deepseek-v4.1-flash-1214` and the saved provider key. It reserves each call against a total of USD 0.1257 using the router price ceilings before sending. It records the returned usage cost or estimates it at USD 0.012 per million input tokens and USD 0.12 per million output tokens. Missing token counts use the request size plus padding and the maximum allowed output. A crash leaves the reservation in place.

```sh
target/debug/examples/dictation.exe --live-synthetic crates/voice/tests/cleanup_writing.json target/results.json target/spend.txt both 2
target/debug/examples/dictation.exe --replay target/results.json target/rechecked.json - both 1
```

Choose `new`, `old` or `both`. The last number sets repetitions. Two passes reverse the order on the second pass. The example saves the input, decision, reason, final text, elapsed milliseconds and each response with its token counts and cost. Replay consumes the recorded responses for that version without network access. It cannot invent an additional retry. Only compare checks offline when the prompts and model inputs are unchanged.

The decision `used` means a whole draft passed. A reason on a successful retry identifies what triggered the extra call. Only Default can return `partial` with original sentences restored. For an edit, `review` means the output is a proposal requiring explicit review. It cannot be applied automatically. A refused edit returns the original selection. A refused dictation returns local cleanup.
