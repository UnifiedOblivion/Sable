# Using Sable with a keyboard or a screen reader

Everything Sable draws on the desktop can be read by Narrator, NVDA and other screen readers, and pressed by Voice Access. It can also be used with the keyboard alone.

## Go to the Dock and the Notches

Press <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>&#96;</kbd>. The keyboard goes to the Dock. Press it again for the Notch, and once more for the Side Notch. **Esc** takes you back to the window you came from. If another app already uses that shortcut, Sable takes ``Ctrl+Alt+Shift+` `` or `Ctrl+Alt+F6` instead. Check or change it in **Settings → Search & Scope → Shortcuts**, under **Dock and Notch**.

A ring marks where you are. The Dock stays on screen while the keyboard is on it, even when it is set to hide.

| Key | What it does |
| --- | --- |
| Arrow keys | Move to the next item in that direction |
| Tab, Shift+Tab | Move to the next or previous group |
| Home, End | Go to the first or last item of the group |
| Enter, Space | Press it |
| Ctrl+Enter | Open a new window of the app |
| Up on a running app | Show its windows. Left and Right choose one, Enter switches to it, and Down or Esc goes back |
| Up, Down, Page Up, Page Down on a level | Change it, by a little or a lot |
| Menu key, Shift+F10 | Open the item's menu |
| Esc | Close what is open, then go back to your window |

Moving along the tabs of a Notch shows each tab as you reach it.

## Menus, Search and capture

| Where | Keys |
| --- | --- |
| Menus | Up, Down, Home and End move. Enter or Space chooses. Right opens a page and Left goes back. Esc closes the menu. |
| Search | Type, then use Up and Down to choose a result and Enter to open it. `Ctrl+K` lists its actions and `Ctrl+P` shows the preview. |
| Capture | Tab goes through the open windows, then the displays. Enter takes the one that is marked. Tab or the arrow keys then move along the tools, and Enter or Space presses one. Each tool also has its own letter. Esc cancels. |

## Files

`F6` goes from one part of the window to the next: the list, the preview, the side, the tabs, the path, the filter and the heads of the columns. `Shift+F6` goes back. A ring marks the part you are in.

| Key | What it does |
| --- | --- |
| Arrow keys, Page Up, Page Down, Home, End | Move through the list. With Shift they choose on the way, with Ctrl they only move |
| Letters | Go to the next name that begins with them |
| Enter, Ctrl+Enter | Open it, or open it in a new tab |
| Space | Show what is in a file. The arrow keys turn its pages when the preview has the keyboard, and Shift+Left and Shift+Right change its width |
| Alt+Left, Alt+Right, Alt+Up | Back, forward, and to the folder above |
| Ctrl+L | Type a path |
| Ctrl+F | Filter the list. Pressed again in the filter, it looks in the folders below as well, and Esc ends that |
| Ctrl+T, Ctrl+W, Ctrl+Tab | New tab, close it, next tab |
| `Ctrl+\`, then Tab | Show two folders, and go to the other one |
| Ctrl+H | Show or hide hidden files |
| Ctrl+Shift+P | List every command with its key |
| Menu key, Shift+F10 | Open the menu |

A screen reader hears each file with its type, date and size, whether it is chosen, and its place among all of them. It hears when you come to another folder and how many files are there, when a folder takes long or can't be opened, and what a command has changed. A name with hidden signs that turn the text round says so.

Files follows the text size of Windows (**Settings → Accessibility → Text size**) up to 225%. With Reduced motion nothing slides or fades.

## What a screen reader hears

- The name of each item and how it stands: how many windows an app has open, whether an agent is waiting for you, whether a switch is on, how far a level is up.
- Its place in a list and its shortcut, where it has one.
- The words of a dictation, an answer, a review and an approval.

Sable also speaks up when something changes by itself: it starts to listen or think, an answer arrives, a capture is saved to the Shelf, a timer finishes, an update is ready, or an agent needs you. Each is said once. Only what needs an answer from you interrupts.

When Sable reads its answers aloud, your screen reader says only that the answer is ready, so the two don't talk over each other.

## Contrast themes

Turn on a contrast theme in Windows and the Dock, both Notches, Search, menus, cards, previews and the capture tools use its colours. Glass becomes solid, every panel and button gets a border, and glows and shadows go. App icons and status lights keep their own colours, and each status is also written in words. Turn the theme off and your own look returns.

## What doesn't work yet

- Drawing a region or a Circle needs a pointer. From the keyboard, a capture takes a whole window or display.
- Pinned captures can't be reached with the keyboard.
- Pins on the Dock can't be put in a new order from the keyboard. Use **Settings → Dock**.
- In Files, tabs can't be put in a new order from the keyboard, and the line between two folders can't be moved.
- The text size of Windows changes Files only. The Dock, both Notches and Search keep theirs.
- A screen reader reads the text in Search as a whole, not letter by letter as you move the caret.

## How it works

Sable builds the list a screen reader sees only when one asks for it. Without one, and with the keyboard elsewhere, nothing is built, stored or announced. The list takes its positions from the same code that handles clicks, so both always agree.
