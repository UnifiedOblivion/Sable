#!/usr/bin/env bash
# Prepare an opt-in A/B build. No downloads, credentials, or requests.
# Run from the project root, then use cargo rustc as in the example.
set -eu
out=target/dictation-083
mkdir -p "$out/cleanup"
for file in cleanup.rs cleanup/{guard,lists,marks,points,prompt,speech,tokens,tongue}.rs; do
    git show "0c915ad:crates/voice/src/$file" > "$out/$file"
done
# Make the old exhaustive matches compile with today's enum. The runner
# maps the new choice to Coding before invoking any 0.8.3 code.
sed -i 's/CleanupStyle::Code =>/CleanupStyle::Code | CleanupStyle::ConciseCode =>/' \
    "$out/cleanup.rs" "$out/cleanup/prompt.rs"
printf '%s\n' 'mod cleanup;' > "$out/mod.rs"
