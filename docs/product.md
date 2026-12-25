# Butterfile: product scope

Status: the Windows version is in development, December 23, 2026. App name: **Butterfile** (butterfly + file, with a hint of "smooth as butter"). The trademark and the domain name have not been registered yet.

A desktop app that manages files on remote servers as comfortably as Windows File Explorer, with a terminal inside. Runs on Windows and macOS.

The app is in English only.

## Screen layout

```
┌──────────────────────────────────────────────────────────────┐
│ [web-01 ×] [db-01 ×] [+]                                     │  tabs
├──────────────────────────────────────────────────────────────┤
│ ←  →  ⟳   / var / www / site              [ search folder  ] │  navigation
├───────────────┬──────────────────────────────────────────────┤
│ ⌄ Production  │ Name        Modified      Size   Owner  Mode │
│    web-01   ● │ assets/                                      │
│    db-01    ● │ index.html                                   │  file list
│ › Test        │ ...                                          │
│ › Personal    ├──────────────────────────────────────────────┤
│               │ Terminal | Transfers                      ×  │  bottom panel
│               │ $ _                                          │
├───────────────┴──────────────────────────────────────────────┤
│ 87 items · 2 selected                     1 transfer running │  status bar
└──────────────────────────────────────────────────────────────┘
```

## Requirements

- **Tabs:** At the very top. Each server connection is a tab.
- **Navigation bar:** Below the tabs: back, forward, refresh, folder path and search box.
- **Typing a path:** The address bar shows the folders as buttons. A click beside them, Ctrl+L or Alt+D (Command+L on macOS) turns it into a text field. It takes full paths, paths that start at the open folder, and `~`. The path of a file opens its folder with the file selected. If nothing is there, the open folder stays.
- **Right-click menu on the server:** Download, rename, permissions, copy path, delete, new folder and new file.
- **Server list:** Saved servers on the left. A group is optional; servers without one are under "Ungrouped". Each group opens and closes, and stays in the list when it is empty. Dragging a server moves it into or out of a group.
- **Managing groups:** "New group" is below the list, next to "Add server". A group has a name, one of eight colors and a list of its servers; all three can be changed later in one dialog. The buttons on a group or server appear when it is pointed at and open the same menu as a right click. Groups can be moved up and down.
- **Adding a server:** The address field also takes a pasted command or link, such as `ssh me@example.com -p 2222`, and fills in the other fields. Private keys in `~/.ssh` are offered in a list, and "Browse" opens the file window of the operating system for a key kept elsewhere. A mistake is explained at the field it is about.
- **S3:** "Type" in the same dialog chooses an SFTP server, Amazon S3 or another S3 service, which also needs its address. S3 has an access key and, optionally, a bucket and a region. Without a bucket all buckets are listed, which the key must allow. S3 has no terminal and no permissions, so both are hidden; the bottom panel shows only transfers.
- **Theme:** Dark, light, or the same as the system. Dark is the default. It applies at once to all windows, including the terminal and the editor.
- **File list:** The main area in the middle. Shows name, date, size, ownership and permissions.
- **Drag and drop:** Between the computer and the server, and between folders on the server.
- **Terminal:** Opens and closes at the bottom of the window, connected to the server of the tab.
- **Selecting:** With Ctrl, Shift, or by dragging an area with the mouse. As in Explorer, dragging an icon or a name moves the file; dragging from anywhere else in the list selects an area.

## Decisions (December 23, 2026; all approved)

1. **Local files:** The default view is a single panel with only the server. A button opens a second panel next to it with the computer's files; the divider between them can be dragged.
2. **Transfers:** A second tab next to Terminal in the bottom panel. Progress, speed, pause, cancel and retry after an error are here.
3. **Date column:** The modification date instead of the creation date. OpenSSH's SFTP service does not send the creation date.
4. **Protocol:** SFTP only in the first version. S3 was added on December 25, 2026, Amazon's first. FTP/FTPS in the second version; those connections have no terminal.
5. **Same server in several tabs:** Allowed. Each tab has its own folder and terminal.
6. **Search:** In the first version, filters the list of the open folder. Searching subfolders comes in a later version.
7. **Group color:** Each server group has a color, chosen when the group is created and changed at any time. It shows which environment you are working in.
8. **Undoing a move:** After a move within the server, "Undo" is offered for a short time.
9. **First launch:** With no saved servers, only "Add server" is offered in the middle. With no open tab, refresh, search, the computer panel and the terminal are disabled.
10. **Lost connection:** After three failed attempts, automatic retries stop and "Reconnect" appears. The last list stays visible but faded; files cannot be dragged in the meantime.
11. **Host key:** The first connection shows the fingerprint and asks for approval. If the key has changed, the prominent choice is "Do not connect"; the new key can be saved only after the "I verified the change" box is checked.
12. **macOS window:** Window buttons on the left, in the same row as the tabs. The computer panel is called "This Mac". The rest of the layout is the same as on Windows.
13. **Logo:** "The letter B": a B made of a page with a folded corner. The app icon is `app/src-tauri/icons/icon.svg`.

## Behavior rules

- Dragging within the server moves the file; dragging between the computer and the server copies it.
- If the target has files with the same names, nothing is sent until the user decides: overwrite, overwrite only files that are older, or skip them. Both dates and sizes are shown.
- An upload has a temporary name (`<name>.<8 characters>.butterfile-part`) until it is complete, so a stopped upload never leaves an unfinished file under the real name, and a file that is being overwritten stays intact. If the new file cannot get the owner of the old one, or the folder does not allow new files, the old file is written directly.
- On S3 a file appears, or changes, only when all of it has arrived. If a large upload is stopped, the pieces already sent are deleted. Saving a file keeps its type, cache settings and other metadata. A new folder is an empty object whose name ends in `/`. If a file and a folder have the same name, neither is deleted.
- Changing permissions affects only the selected items, not what is inside a selected folder. If the items differ, only the boxes the user touches change. For a link, the permissions of its target are shown and changed.
- A new file is empty and never replaces an existing one.
- Closing the app while transfers run asks first. If the user agrees, they are stopped and unfinished files are removed.
- If the server asks for the password as a question, the saved password is sent once by itself. Any other question, such as a one-time code, is shown to the user; the answer is not saved. If the login fails, the message says what the server accepts.
- When the connection is lost, the tab does not close; the state is shown and reconnecting is offered.
- For accounts that cannot open a terminal (SFTP access only), the panel says why.
- Updates install automatically when the app closes, on both platforms, unless the user turns this off in the settings. "Restart to update" in the status bar installs at once. A running transfer is never cut off without asking.
- Double-clicking a file on the server opens it in its own window: text in an editor, pictures, video and sound in a viewer. Other files are only explained, not shown. Ctrl+S (Command+S on macOS) saves; closing a window with unsaved changes asks first. If someone else changed the file in the meantime, the user is asked before it is overwritten.

## Not in the first version

- FTP/FTPS and other kinds of storage
- On S3: renaming and moving folders, and files over 5 GB; creating buckets
- Direct transfer between two servers
- Folder synchronization

## Technical risks

| Risk | Why it matters | How to test it |
|---|---|---|
| Dragging a file from the server to Explorer or Finder | The file is not on disk yet; each platform needs its own native code | A small prototype on both platforms. If it fails, the second panel and the "Download" command are enough |
| Folders with 10,000+ files | If the list stutters, the app feels slow | A list that draws only visible rows, with memory and scrolling measurements |
| Different look on macOS | Tauri uses a different web engine there | Regular trials on a real Mac |

## Open points (December 23, 2026)

- Tauri 2 is approved. The macOS version was tried on a real Mac on December 24, 2026 and worked, including an automatic update, quitting with unsaved changes, and video.
- Work started with Svelte; the user has not explicitly approved it.
- A paused job keeps its place among the two jobs that run at the same time.
- The trademark and the domain name have not been registered.
- The prototype, the first measurements and the design sources are in a separate repository: `oktayd98/butterfile-prototype`.
