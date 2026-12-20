# Voice controls in Sable

Use **Ask** for commands. **Dictate** writes what you say, even when the words sound like a command. **Edit** revises a selection. The default shortcuts are listed below. If you’ve changed them, check **Search & Scope → Keyboard shortcuts**.

## Dictate and edit

1. Hold **Ctrl+Win** to dictate. For hands-free recording, double-tap the shortcut and press it again to finish. Choose a different gesture in **Voice & Assistant → Transcript**. Each take ends automatically after 30 minutes.
2. Scroll the transcript with the wheel or drag its scrollbar. Return to the bottom to follow new words.
3. For an on-screen reference, click **Circle** on the listening panel and draw a loop. If you started in hold mode, Sable switches to hands-free and you can release the shortcut. You can also start with **Ctrl+Shift+1** before recording. Choose **Dictate** to recognize text locally or **Ask about image** to turn the current take into a question. In cloud mode, the latter sends the selected crop and question to the configured model. You can switch off **Circle during dictation** in **Context**.
4. Select editable text and press **Ctrl+Alt+E**. Say “Make this more concise and keep every detail.” Review the revision before applying it. If the app doesn’t expose the selection to Windows, copy it and run **Edit clipboard** from Search. That action copies the revision back.

During review, choose **Show original** or **Show revision** to compare versions. Sable underlines changed words and flags changed numbers. Long rewrites or a word that wraps across lines can hide the underlines. You can still compare the full texts. Press **Esc** to cancel.

## Teach Sable how you write

- In **Voice & Assistant → Dictionary**, search by spelling or spoken form. Choose a category under **Built-in terms** or select **Show all** to browse every group. Select a term to see how Sable hears it. Choose a spoken form to edit it, use its × to remove that form, or choose **Delete term** to remove every form of that spelling.
- **Undo** reverses the last change. **Restore built-ins** replaces all built-in edits and deletions with the factory list after confirmation. Your personal words and snippets stay in place and take priority when the spoken form matches.
- Test a rule with **Try a phrase** using “check 11 labs and open router.” Choose a writing style under **Preview only** to compare local cleanup without changing the style you dictate with. The preview skips screen context and AI cleanup.
- **Writing** sets your main style. In Cloud mode, **Default** can also polish takes of eight words or more (**Voice & Assistant → Writing → Polish with the cleanup model**) after local rules run, removing false starts, restarted sentences, and repeated points while keeping your phrasing. Sable accepts the polished answer only when every number (unless self-corrected), negation, condition, and at least 90% of content words stay intact; otherwise the local text stands. Short replies skip this extra polishing step. Cloud transcription can still send audio to your provider. Personal spellings and snippets always apply locally afterward. In **Edit**, saying “polish this” applies the same polish to the selected text. Open a style's instructions to add guidance (requires a local language model or cloud cleanup; in cloud mode the provider receives the draft and instructions). **Raw** skips cleanup, screen corrections, the dictionary, and snippets.
- **Styles by app** recognizes familiar editors, terminals, mail apps, messengers and note apps. Search by name, browse for an executable, or paste a path. Drag a row onto a style or use the row’s menu. An assignment applies to every executable with the same filename. Choose **Main style** to follow your default, or reset the assignment to allow automatic matching again. Saying “Set the writing style for Slack to default” makes Slack follow the main style. Say “Set the writing style for Slack to automatic” to return it to automatic matching.

## Read the status lights

Open **Appearance → Status lights**. Choose **Matrix** for motion, **Still** for fixed patterns or **Classic** for the original icons. Open **Customize status lights** to replay the patterns, choose a color scheme or adjust the glow. Reduced motion and turning off icon animations both keep the lights still.

During final transcription, the up arrow indicates a cloud request and the rotating ring indicates local transcription. Writing appears when Sable finishes dictation or revises a selection. Ask shows the search, thinking and speaking states separately. An amber exclamation mark calls for attention, including edit review and agent approval. A red cross indicates an error. These two colors stay consistent when you switch to Accent or Pearl.

You can also say “Set status indicators to still,” “Set indicator color to pearl” or “Set the interface style to Dither” in Ask.

## Control Sable and Windows

Start a fresh **Ask** with **Ctrl+Win+Shift**. Direct commands run on the PC after transcription. Cloud transcription can still send speech to your provider. Sable does not execute commands from a model reply, an image or a follow-up question.

| Goal | Say |
| --- | --- |
| Change Sable’s appearance | “Set control corners to subtle” or “Set icon style to Carbon” |
| Change motion | “Set animation speed to Brisk” or “Set motion to balanced” (Full, Balanced, Reduced, or Windows) |
| Adjust the Dock | “Set hover lift to 75 percent” or “Set indicator intensity to 130 percent” |
| Tune voice, Notch and Side Notch | “Set speech volume to 60 percent”, “Set Notch scale to large”, “Set Side Notch size to large”, or “Turn on notch temperature” |
| Pick a writing style | “Set my writing style to coding” or “Set the writing style for Slack to concise” |
| Reverse a voice change | “Undo last setting” works during the same session if the setting hasn’t changed again. |
| Open or manage an app | “Open VS Code”, “Minimize this window”, “Close this window” or “Quit Discord”. Closing a window or quitting an app requires confirmation. |
| Search inside an app | “Search Notepad for release notes”. Sable needs an accessible Find field. |
| Adjust one app | “Set Slack volume to 30 percent”. The app needs an active audio session. |
| Find media | “Find photos of London” or “Make a playlist of jazz” |

Media search checks the Windows Pictures or Music folder, including subfolders, with a limit of 25,000 entries and 500 matches. It checks file and folder names and samples descriptive tags from up to 600 local files for up to four seconds. It doesn’t analyze image contents. Explorer selects the first matching photo. Each playlist is a new M3U8 file in Music.

## Search the web and research

Cloud Ask can look things up. Ask the question the way you would ask a person. Sable searches when the answer depends on something current or specific, such as a price, a release, a score or a recent event. It answers general knowledge directly.

| Goal | Say |
| --- | --- |
| Get a current answer | “What’s the latest stable Rust version?” |
| Force a search | “Search the web for…” or “Look up…” |
| Get a cited report | “Research heat pumps versus gas furnaces in cold climates” or “Look into…” |
| Set the depth | “Do a quick research on…” or “Do a deep dive on…” |
| Cancel a report | “Stop the research” |

1. A search answer is spoken and shown on the Notch like any Ask reply.
2. Research runs in the background, so you can keep working or dictating. Sable runs one report at a time. A quick report takes under a minute and a deep one a few minutes.
3. When the report is ready, the Notch reads a short summary. Choose **History** to read the whole report.
4. A report opens with the answer, then key findings, the sections the question needs, how sure the evidence is, and next steps. Each numbered citation opens its source in your browser. The last line shows the date, the number of searches, the model and the cost.

Choose when Ask may go online in **Voice & Assistant → Web search and research**:

- **Automatic** lets the Ask model decide. This is the default.
- **When asked** searches only after a phrase from the table above.
- **Off** keeps the Ask shortcut offline. **Ask with Web Search** in the menu still searches.

Pick the model that writes reports under **Research** in **Voice & Assistant → OpenRouter models**. Stronger models cost more per report.

A search or research request carries your spoken question and, for a follow-up, the earlier question and answer. It never carries your memories, the screen or anything a connected tool returned. Searches run through Exa on OpenRouter and are billed to your OpenRouter key: about $0.007 per search plus the model’s tokens. A report uses 3 to 10 searches. A citation appears only when its page was returned by a search in the same run. Local mode has no web access.

## Give Ask a memory

1. Go to **Settings → Search & voice → Memory → Add memory** or say “Remember that I use Rust for desktop projects” in Ask. The spoken shortcut opens an unsaved draft. With cloud transcription, the speech still goes to your speech provider. Type private information directly in Settings.
2. Leave the topic field empty for a general preference. To limit it to certain questions, enter up to five topics separated by commas. “Sable, desktop apps” matches either phrase. Sable prioritizes topic matches, then the newest general entries, up to six per question.
3. Choose **Allow in cloud Ask** only for details your configured provider may receive. This starts off. You can preselect it for new drafts without changing existing entries. Learned preferences always start local. Personalized replies use the Windows voice.

**Review** suggests a preference after a clear statement such as “I prefer metric units.” **After two Asks** saves it locally after two separate requests. Only answer length, bullet points, units and time format qualify. Sable keeps the preference, never the full request, in Memory. **Off** clears pending suggestions. The main switch pauses learning and recall together.

Start with “Using my memories, …” to ask without connected tools or screen context. Memory applies to new spoken Ask questions. Web searches, research, follow-ups, image questions, desktop actions, requests with connected tools, Dictate and Edit skip it. Use **Open memory** in Ask to find, edit, pause or forget entries. Forgotten automatic preferences stay dismissed until you allow them again. Windows encrypts the memory file for your account. Ask history is separate and can contain details that appeared in a reply.

## Find an earlier answer

1. Choose **History** on an Ask reply, search for **Ask history**, or open **Settings → Ask history**. “Show previous answers” also opens this page when voice actions are enabled.
2. Type words from the question or answer. Use the arrow keys to move between matches and Enter to focus the answer. The star above the list filters to starred exchanges. The star above the answer marks the selected exchange.
3. Use **Copy answer** or **Save as note** for a separate copy. In a research report, select a citation number or a row under **Sources** to open that page in your browser. The two A buttons change reading size. The list button at the bottom left hides excerpts.
4. Choose **Follow up** and check the provider before starting. When you finish speaking, Sable includes the selected question and answer as context for the new question. It leaves earlier images out. You can navigate between linked questions that are still in the list.

Sable reads the saved responses in the most recent 256 Shelf items on this PC. Older questions can have shortened titles. Saving is on by default, as it was for Shelf replies. Turn off **Save Ask history** to stop saving new exchanges. Removing an exchange removes it from the Shelf too. Copies made in Notes & Alerts stay separate.

## Adjust Search previews

In **Search & Scope → Preview pane**, choose **Off** under **Icon lighting** to remove the glow. **Neutral**, **Icon color** and **Accent** let you choose its source. Adjust intensity, icon size, row style and whether the right pane shows paths or local images. Reset appearance leaves both visibility choices alone.

While searching, drag the divider to change the width or press **Ctrl+P** to toggle the pane. Images up to 32 MB can show a thumbnail, dimensions and size. The file icon stays in place if Windows can’t decode the picture or it’s a cloud placeholder.

You can also say “Set preview lighting to neutral”, “Set glow intensity to 20 percent”, or “Set answer text size to 16” in Ask.

## Adjust Dock previews

In **Dock → Window previews**, the first delay controls how long you rest on a running app. **Brief pause** waits half that time on each neighboring app, between 90 and 180 ms. **Full delay** repeats the first wait and **Instant** switches immediately. Moving back to the original app or into its preview cancels the switch.

**Private previews** replaces window titles and live thumbnails with app icons and window numbers. It affects Sable’s Dock only.

## Notes and alerts

Say “Take a note, review the build on Monday”, “Remind me to check the build in 20 minutes” or “Set an alarm for 8:30 AM”. Open **Notes & Alerts** to search, edit, delete, or snooze a past alert for ten minutes. **Ctrl+Enter** saves the current draft.

Sable saves up to 500 entries locally in the current Windows account. Alerts are one-time Windows notifications. Alarms also request a system sound. Keep Sable running and the PC awake for timely delivery. Missed alerts are checked on return. Windows notification and sound settings can affect what you see and hear.

Turn off **Sable and Windows actions** on this page to disable direct voice commands. Change credentials, screen permissions and cloud providers manually in Settings.
