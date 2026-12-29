# Voice controls in Sable

Use **Ask** for commands. **Dictate** writes what you say, even when the words sound like a command. **Edit** revises a selection. The default shortcuts are listed below. If you’ve changed them, check **Search & Scope → Shortcuts**.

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
- **Writing** sets your main style. **Raw** skips cleanup, screen corrections, the dictionary and snippets. Open a style's instructions to add guidance. Guidance needs a local language model or cloud cleanup, and in Cloud mode the provider receives the draft and the instructions.
- **Concise coding** turns rambling technical speech into short, ordered prompts while keeping technical spellings, flags and paths. Say “Set my writing style to concise coding” or choose it in the Notch. To use it across editors, terminals and coding agents, turn on **Use Concise coding in coding apps** under **Automatic styles**. Coding remains the default for those apps. Your individual choices take priority.
- **Styles by app** recognizes familiar editors, terminals, mail apps, messengers and note apps. Search by name, browse for an executable, or paste a path. Drag a row onto a style or use the row’s menu. An assignment applies to every executable with the same filename. Choose **Main style** to follow your default, or reset the assignment to allow automatic matching again. Saying “Set the writing style for Slack to default” makes Slack follow the main style. Say “Set the writing style for Slack to automatic” to return it to automatic matching.

## How dictation is cleaned up

Every style except **Raw** removes filler, stutters, abandoned openings and clear repeats, and keeps the correction when you change your mind. Choose how much further Sable goes.

| Strength | What changes |
| --- | --- |
| Light | Keeps your phrasing and the pauses between sentences. |
| Balanced | Also joins a sentence that a pause split, when pause smoothing is on. |
| Thorough | Also combines adjacent versions of a point when one supplies more detail. |

A rule acts only when its pattern is clear. If a phrase could be read two ways, Sable leaves it as you said it.

- **Correct yourself.** “Send it Tuesday, no wait, Wednesday” becomes “Send it Wednesday.” Sable also understands “sorry”, “I mean”, “actually” and “scratch that” when the replacement is clear.
- **Say a mark.** Use “comma”, “period”, “question mark”, “semicolon”, “new line”, “new paragraph”, or “quote” and “end quote”. “Remove the comma” stays as words.
- **Lists and paragraphs.** Say “first”, “second” and “third” to number steps, or “bullet” to mark items. Sable also formats three or more separate steps, questions or requests as a list, and **Notes** uses bullets by default. Short groups such as “red, white and blue” stay together. Turn off **Format lists automatically** to keep them in prose. A change of subject can start a paragraph.
- **Where line breaks go.** Desktop chats such as T3 Code and Claude can take lists. Sable pastes one line into recognized terminals and single-line fields. If an app can contain a terminal and Sable cannot identify the field, dictation stays on one line. An edit of a multiline selection keeps its lines. Copy-only keeps the original line breaks in Raw.
- **Developer terms.** “X high” and “extra high” become `xhigh` when they name an effort level. “Node dot JS” becomes `Node.js`. These spellings run on this PC after cleanup. Dictionary entries and on-screen terms take priority.
- **Ask a question.** A clear question gets its question mark. Sable doesn't add a final period to a fragment, a terminal line or a sentence that is already open on screen.

### Polish with the cleanup model

In Cloud mode, **Default** can also send takes of eight words or more to the cleanup model (**Voice & Assistant → Writing → Polish with the cleanup model**). The model gets the text after the local rules have run. Shorter takes skip this step.

Sable checks each reply for changed facts: numbers, names, conditions, negations, questions and certainty. If something looks off, Sable checks and repairs the text once more. If a fact is still at risk, or the model takes too long, you get the version made on this PC. Cloud cleanup waits up to 15 seconds for Default without custom instructions and 25 seconds for other styles. Short takes have shorter limits. Local models get three times as long.

Personal spellings and snippets are applied on your PC afterward and never go to the cleanup model. Cloud transcription can still send audio to your provider.

In **Edit**, select text and ask for a change such as “Make this more concise and keep the deadline” or “Turn this into bullets.” Sable can rearrange paragraphs and lists. It checks rewrites for changed facts, links and code, and can repair a draft once more. If a doubt remains, Sable shows the draft for review and names what to check instead of discarding it.

## Choose how Sable hears and speaks

- **Transcription on this PC.** In Local mode, download a model in **Speech model library**. **Parakeet** is the recommended one: it knows 25 languages and answers sooner than Whisper on the same PC. Whisper Base takes your dictionary as a hint, and Parakeet doesn't. In a loud room, try both. A model is loaded for one recording and its memory is given back afterwards.
- **Names for transcription.** On by default in Cloud mode, with a switch to turn it off. With the local engine, nothing is sent. Sable sends up to 40 names with each dictation and Ask recording so they're spelled right: words from your dictionary and open apps, and nothing else. They go to OpenRouter and the host of the chosen model. A person's name goes only if it's in your dictionary. Closed apps, playlists, contacts, window titles and names with a longer number stay on this PC. Models that take no names get none.
- **Live words over OpenRouter.** Off until you turn it on. Words appear while you speak without a Deepgram key. ElevenLabs Scribe v3 Live hears the recording as well as your transcription model and costs $0.22 per hour of recording on top (Dec 2026). The finished text still comes from your transcription model. If the live connection ends, Sable goes on with short pieces as before. **Only hosts that store nothing** in **Settings → Ask** doesn’t cover this connection. It covers Ask recordings, not dictation.
- **Spoken replies.** A cloud voice starts as soon as enough of the reply has arrived. If it breaks off, the Windows voice says the rest.
- **Speaking rate.** Voices that have a rate of their own get it from Sable. For the others your PC makes the voice faster or slower and keeps its pitch.

## Read the status lights

Open **Appearance → Details** and find **Status lights**. Choose **Matrix** for motion, **Still** for fixed patterns or **Classic** for the original icons. Open **Customize status lights** to replay the patterns, choose a color scheme or adjust the glow. Reduced motion and turning off icon animations both keep the lights still.

During final transcription, the up arrow indicates a cloud request and the rotating ring indicates local transcription. Writing appears when Sable finishes dictation or revises a selection. Ask shows the search, thinking and speaking states separately. An amber exclamation mark calls for attention, including edit review and agent approval. A red cross indicates an error. These two colors stay consistent when you switch to Accent or Pearl.

You can also say “Set status indicators to still,” “Set indicator color to pearl” or “Set the interface style to Dither” in Ask.

## Control Sable and Windows

Hold **Ctrl+Win+Shift** and say what you want, or open Search (**Alt+Space**) and type it. Press **Ctrl+Win+Shift** again or **Esc** to stop an action at any time.

Sable handles the requests below on your PC after transcription, including several in one sentence: “Open Slack, turn Spotify down and lock my PC.” Cloud transcription can still send your speech to your provider. This works in English. For other phrasing and other languages, Ask can let your model choose from a fixed list of actions once you allow that in **Settings → Ask**.

Only your own words count. Sable runs what your model picks when the app, address and numbers are in what you said; otherwise it asks. After reading a window, web page, image or connected tool, Sable asks before any further action unless your words asked for that exact action, and never touches an app or site you didn’t name. A link opens without asking only when its label is harmless (such as “Next page”) and it stays on the same site; for any other link, the prompt shows where it leads. Anything you decline won’t be asked again in the same request. Ask for actions that don’t need reading first: “Mute Spotify, then read me Discord.” Requests longer than about 4,000 characters are answered without changing anything. Text in quotes is treated as text to write or search for, never as a command.

Sable writes your own words into an app without asking. If the model changes or shortens them, or the field belongs to someone you didn’t name, you’ll see the full text and field name first. Longer text opens in a review with **Apply**, **Copy** and **Cancel**.

After Sable checks the result, the Notch tells you what happened. If nothing changed, it says so regardless of what the model answers. When a change can be reversed, **Undo** appears briefly beside it and undoes everything from that request. Actions that can’t be undone, like force quitting an app, restarting your PC or replacing text, always ask first in the Notch. Sable never types passwords, handles payments, types into terminals or reads password managers and private windows (in Chrome, Edge, Firefox, Vivaldi and Brave). Where Vivaldi hides its address bar, Sable can’t tell whether the window is private and reads nothing there either.

| Goal | Say |
| --- | --- |
| Change Sable’s appearance | “Set control corners to subtle” or “Set icon style to Carbon” |
| Change motion | “Set animation speed to Brisk” or “Set motion to balanced” (Full, Balanced, Reduced or Windows) |
| Adjust the Dock | “Set hover lift to 75 percent” or “Set indicator intensity to 130 percent” |
| Tune voice, Notch and Side Notch | “Set speech volume to 60 percent”, “Set Notch scale to large”, “Set Side Notch size to large”, “Set the visualizer to Horizon” or “Turn on notch temperature” |
| Pick a writing style | “Set my writing style to coding” or “Set the writing style for Slack to concise” |
| Switch Windows to dark or light | “Turn on dark mode” or “Light mode”. Say “Make Sable dark” to change only Sable. |
| Reverse a voice change | “Undo last setting” works during the same session if the setting hasn’t changed since. “Undo” right after a change does the same. |
| Open or manage an app | “Open VS Code”, “Minimize this window”, “Close this window” or “Quit Discord”. An app that asks you something stays open and comes to the front. An app that keeps working after its windows close is left running, and Sable tells you. |
| Close an app that hides in the tray | “Close Discord” ends it too. “Close this window” closes only the window. |
| End an app that doesn’t respond | “Force quit Discord”. Sable asks first, because unsaved work may be lost. |
| Place a window | “Put Discord on the left”, “Move Slack to the other screen” or “Keep this window on top” |
| Change a Windows setting | “Turn on night light”, “Switch the sound to my headphones” or “Set the brightness to 40 percent” |
| Set a timer | “Start a timer for 25 minutes” or “Stop my timer” |
| Lock, sleep or restart | “Lock my PC” or “Restart the PC”. Sable asks first, except for locking and turning off the screen. |
| Work inside an app | “Mute me in Discord”. Once you allow it in **Settings → Ask**, your model reads the control names and list rows in that window, such as mail subjects, chats and file names. A connected tool gets none of that unless you ask for the tool and approve what it receives. Pressing a key or moving the mouse stops Sable while it types. Say “Go on” to continue. |
| Follow up on the last request | “And Discord too”, “a bit more”, “the other one” or “Undo that” |
| Search inside an app | “Search Notepad for release notes”. Needs **Work inside apps** and an accessible Find field. |
| Open or search in a browser | “Open YouTube and search for lofi” or “Open the first result”. A site opens without asking when you named it. Opening the first result needs **Work inside apps**. |
| Manage browser tabs | “Open a new tab”, “Go to my Gmail tab”, “Next tab”, “Close this tab”, “Go back” or “Reload”. Works in Chrome, Edge, Firefox, Vivaldi and Brave (not Microsoft Store builds). Switching, closing and page controls need **Work inside apps**. |
| Change the PC’s volume | “Turn the volume down”, “Set the volume to 30 percent” or “Mute” |
| Adjust one app | “Set Slack to 30 percent”, “Turn Slack down” or “Mute Slack”. The app needs an active audio session. |
| Control what plays | “Pause”, “Next song”, “Skip to 2:10”, “Shuffle” or “Play this song on repeat” |
| Find and play music | “Play my gym playlist”, “Search Spotify for Queen” or “Add this song to Road Trip”. See [Music players](players.md) for what each player supports. |
| Find media | “Find photos of London” or “Make a playlist of jazz” |

A terminal closes the same way its close button does, without asking, even while a command is running.

Media search checks your Windows Pictures or Music folder, including subfolders, up to 25,000 entries and 500 matches. It checks file and folder names and samples descriptive tags from up to 600 local files for up to four seconds. It doesn’t analyze image contents. File Explorer selects the first matching photo, and each playlist is saved as a new M3U8 file in Music.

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

Choose when Ask may go online in **Settings → Ask → Web search and research**:

- **Automatic** lets the Ask model decide. This is the default.
- **When asked** searches only after a phrase from the table above.
- **Off** keeps the Ask shortcut offline. **Ask with Web Search** in the menu still searches.

Pick the model that writes reports under **Research** in **Voice & Assistant → OpenRouter models**. Stronger models cost more per report.

A search or research request carries your spoken question and, for a follow-up, the earlier question. The earlier answer is included only if it came from the web or from a model that received nothing from this PC. Answers from before you last started Sable are also left out. Sable tells you when it leaves out an answer your question refers to. The request never carries your memories, the screen or anything a connected tool returned. Searches run through Exa on OpenRouter and are billed to your OpenRouter key: about $0.007 per search plus the model’s tokens. A report uses 3 to 10 searches. A citation appears only when its page was returned by a search in the same run. Local mode has no web access.

## Give Ask a memory

1. Go to **Settings → Memory → Add memory** or say “Remember that I use Rust for desktop projects” in Ask. The spoken shortcut opens an unsaved draft. With cloud transcription, the speech still goes to your speech provider. Type private information directly in Settings.
2. Leave the topic field empty for a general preference. To limit it to certain questions, enter up to five topics separated by commas. “Sable, desktop apps” matches either phrase. Sable prioritizes topic matches, then the newest general entries, up to six per question.
3. Choose **Allow in cloud Ask** only for details your configured provider may receive. This starts off. You can preselect it for new drafts without changing existing entries. Learned preferences always start local. Personalized replies use the Windows voice.

**Review** suggests a preference after a clear statement such as “I prefer metric units.” **After two Asks** saves it locally after two separate requests. Only answer length, bullet points, units and time format qualify. Sable keeps the preference, never the full request, in Memory. **Off** clears pending suggestions. The main switch pauses learning and recall together.

Start with “Using my memories, …” to ask without connected tools or screen context. Memory applies to new spoken Ask questions. Web searches, research, follow-ups, image questions, desktop actions, requests with connected tools, Dictate and Edit skip it. Use **Open memory** in Ask to find, edit, pause or forget entries. Forgotten automatic preferences stay dismissed until you allow them again. Windows encrypts the memory file for your account. Ask history is separate and can contain details that appeared in a reply.

## Find an earlier answer

1. Choose **History** on an Ask reply, search for **Ask history**, or open **Settings → Ask history**. “Show previous answers” also opens this page when voice actions are enabled.
2. Type words from the question or answer. Use the arrow keys to move between matches and Enter to focus the answer. The star above the list filters to starred exchanges. The star above the answer marks the selected exchange.
3. Use **Copy answer** or **Save as note** for a separate copy. In a research report, select a citation number or a row under **Sources** to open that page in your browser. The two A buttons change reading size. The list button at the bottom left hides excerpts.
4. Choose **Follow up** and check the provider before starting. When you finish speaking, Sable includes the selected question and answer as context for the new question. It leaves earlier images out. If the follow-up goes to the web, see **Search the web and research** for what goes with it. You can navigate between linked questions that are still in the list.

Sable reads the saved responses in the most recent 256 Shelf items on this PC. Older questions can have shortened titles. Saving is on by default, as it was for Shelf replies. Turn off **Save Ask history** to stop saving new exchanges. Removing an exchange removes it from the Shelf too. Copies made in Notes & Alerts stay separate.

## Adjust Search previews

In **Search & Scope → Preview**, choose **Off** under **Icon lighting** to remove the glow. **Neutral**, **Icon color** and **Accent** let you choose its source. Adjust intensity, icon size, row style and whether the right pane shows paths or local images. Reset appearance leaves both visibility choices alone.

While searching, drag the divider to change the width or press **Ctrl+P** to toggle the pane. Images up to 32 MB can show a thumbnail, dimensions and size. The file icon stays in place if Windows can’t decode the picture or it’s a cloud placeholder.

You can also say “Set preview lighting to neutral”, “Set glow intensity to 20 percent”, or “Set answer text size to 16” in Ask.

## Adjust Dock previews

In **Dock → Previews**, the first delay controls how long you rest on a running app. **Brief pause** waits half that time on each neighboring app, between 90 and 180 ms. **Full delay** repeats the first wait and **Instant** switches immediately. Moving back to the original app or into its preview cancels the switch.

**Private previews** replaces window titles and live thumbnails with app icons and window numbers. It affects Sable’s Dock only.

## Notes and alerts

Say “Take a note, review the build on Monday”, “Remind me to check the build in 20 minutes” or “Set an alarm for 8:30 AM”. Open **Notes & Alerts** to search, edit, delete, or snooze a past alert for ten minutes. **Ctrl+Enter** saves the current draft.

Sable saves up to 500 entries locally in the current Windows account. Alerts are one-time Windows notifications. Alarms also request a system sound. Keep Sable running and the PC awake for timely delivery. Missed alerts are checked on return. Windows notification and sound settings can affect what you see and hear.

Turn off **Let Ask act on this PC** in **Settings → Ask** to disable direct voice commands. Change credentials, screen permissions and cloud providers manually in Settings.
