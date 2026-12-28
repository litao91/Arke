# Moving from TSQDir 3.0 to Carol's Explorer

[简体中文速查表](tsqdir.zh-CN.md)

Use **Ctrl+Shift+P** to open the command palette. The command names below are the English
ones. In other languages the palette uses the translated names. The shortcuts assume the
default bindings. You can change them in Settings.

**Two shortcuts have different meanings.** In Carol's Explorer, **Ctrl+D moves the selection to the Recycle Bin**.
To clone a path, choose **Open this folder in the other pane**. **Ctrl+Shift+S** links
navigation. To swap the main panes, choose **Swap the two panes**.

To reuse TSQDir's shortcuts, open **Settings** → **Keyboard shortcuts**, find the
command you want, click **+**, press the shortcut and choose **Use here** to resolve
the conflict. You can also use this page to assign a key to any of the five layouts.

## Split a window

With a folder open, click a layout in the title bar or choose its command in the palette.
The palette also works in a window too narrow for the layout buttons.

| Command | Visible slots | Jump to a pane |
| --- | --- | --- |
| Single pane | 1 | Alt+1 |
| Two panes side by side | 1 on the left, 2 on the right | Alt+1, Alt+2 |
| Two panes stacked | 1 above 3 | Alt+1, Alt+3 |
| Four panes in a grid | 1 and 2 above 3 and 4 | Alt+1 through Alt+4 |
| Four panes side by side | Full-height columns 1, 2, 3 and 4, from left to right | Alt+1 through Alt+4 |

The first slot keeps the open folder. Use **Ctrl+L** in a pane to set its path. Drag the
vertical and horizontal dividers to change the widths and heights. Double-click a divider
to center it. In four columns, dragging a divider resizes its two neighbors. Double-click
any divider to make the columns equal. The grid remembers its own proportions.
Changing layouts hides the unused slots and preserves their folders and history.
Choosing **Single pane** is a way to focus on one folder and come back to the grid later.
**Ctrl+W** closes the active pane or the remaining tab. Widen or enlarge the window if
there is only space for the active pane.

- **Ctrl+F** filters just the current pane. Click a pane’s filter box and choose **Subfolders** to search below it. Press Alt+Down to reopen the scope controls while typing.
- **F5** refreshes the active pane. **Ctrl+Shift+R** refreshes the visible panes.
- **Alt+C** copies to the paired pane. **Alt+M** moves the active pane’s selection there. In a full grid,
  the destination is the other pane in the same row. Four columns use pairs 1 ↔ 2 and 3 ↔ 4.
- **Open this folder in the other pane** sends the path to the next visible pane in reading
  order. From the last pane it wraps back to the first.
- **Compare folders**, **Synchronized browsing** and **Swap the two panes** use the main
  pair. Use slots 1 and 2 in the grid or four columns, or the two visible panes in a two-pane layout.
- To save a layout and its folders, open **Workspaces** in the palette. Choose **Settings**
  → **New windows open to** → **Last tabs** to restore the session at startup, including
  the divider positions and folders in hidden slots. Other startup choices use their own
  folders with the previous window's split.

## Preview a file beside its folder

Click **Preview pane** on the toolbar before or after selecting a file. Use **Details**
at the top right to show or hide its type, size and other properties. With several files
selected in one list, the pane shows a count and **Details** adds a summary. Click **×**
to close the pane. All layouts share your choice, even after a restart.

In the grid and four columns, the pane waits for a selection and makes room for the
other lists while you select across panes. **Space** opens Quick Look independently of
the **Details** switch.

Select a file in any of the four panes and press **Space** for Quick Look. In the grid, the
source column stays on the left and the preview fills the entire right half. In four columns,
the source list stays on the left and the preview uses the remaining three quarters.
Click another item in that list or use the arrow keys to preview it. The viewer has page
controls for PDFs. Press **Space** or **Esc**, or click **×**, to return to the original
folders and divider positions. This describes the built-in viewer. A configured external
viewer handles Space itself.

## Copy files or paths from several panes

1. Click **Select across panes** in the title bar or press **Ctrl+Shift+M**. Files you already selected stay checked. Every list shows checkboxes.
2. Click files in any pane to check or uncheck them. **Shift+click** adds a range within a pane. The bar shows the total and how many panes contribute. Clicking empty space keeps the checks.
3. Click **Copy files** (**Ctrl+C**) or **Copy paths** (**Ctrl+Shift+C**). Paths follow your quoting preference, one per line, in pane and row order. The count includes all checked rows. Each path is copied once.
4. **Clear selection** resets all checks and keeps the mode on. **Esc**, **×** or **Ctrl+Shift+M** clears the checks and exits. If Quick Look is open, the first Esc closes the preview.

Use **Alt+1** through **Alt+4** to switch panes, the arrow keys to move the cursor and **Ctrl+Space** to toggle a file. In checkbox mode **Ctrl+A** selects the current list and keeps checks in other panes. Moving, cutting and deleting only affect the active pane.

With **Select across panes** off, the first **Ctrl+click** keeps the files you selected in the pane that was active when you pressed Ctrl. If that pane has no selection, you start with the file you Ctrl+click. Older highlights in other panes are ignored.

For example, select A and B in pane 1, then hold **Ctrl** and click C in pane 2. **Ctrl+Shift+C** copies the paths of A, B and C.

**Ctrl+click** toggles files in any pane, even after you release Ctrl and press it again. **Ctrl+Shift+click** adds a range. A plain click starts over. **Ctrl+A** selects only the active list. The title bar shows the combined count when several panes contribute. You can also enable **Item check boxes** in Settings.

To send files directly, right-click a selected file and choose **Copy to pane**, then a position and folder, such as **Bottom left · Reports** or **Column 3 · Reports**. With one destination, the command includes its name. Files already in that folder stay there. **Alt+C** and **Alt+M** use the destination marked with the shortcut. Panes hidden by a layout change and automatic navigation highlights are excluded from a combined copy.

## Pane controls added in this port

The first time you open more panes, the app uses the current folder, Documents, Downloads
and the root of the drive containing your profile. If a known folder is unavailable, it
reuses the current folder. Switch between layouts to keep the folders you have opened.
The pane toolbar and drive shortcuts appear with these layouts. Use the palette to change
them at any time.

| Action | How to invoke it |
| --- | --- |
| Dock or hide the quick toolbar | The grip cycles through four edges. Search for **Quick tools** to choose an edge or **Show or hide quick tools**. |
| Resize the side toolbar | Drag its inner edge to show command names. Double-click the edge to return to icons. |
| Show drives and favorite folders | **Show or hide pane drive shortcuts**. Click a drive or favorite to open it in that pane. If the row is too narrow, click **…** for the full list. |
| Zoom one file list | With keyboard focus in the list, press Ctrl+= or Ctrl+- for 10% steps from 70% to 180%. Ctrl+0 or clicking its percentage resets that slot. Quick Look keeps its own zoom. |
| Zoom everything | Ctrl+Shift+wheel, Ctrl+Shift+= or Ctrl+Shift+- changes the interface in 5% steps from 80% to 150%. Ctrl+Shift+0 resets it. Ctrl+Shift with the numeric keypad's plus or minus also works on Windows. Any of these restores the individual panes to 100%. |
| Change colors and transparency | Use the theme button in a wide title bar or **Settings** → **Appearance**. **Color preset** applies one of ten palettes or restores the default colors. **Pane and toolbar appearance** adjusts opacity, active border and corner radius. |
| Keep this window above others | Choose **Keep window on top** on Windows or use the pin in a wide title bar. Repeat to unpin. |

## File and audit tools added in this port

Open a folder and choose **File tools** from the palette or click the lightning bolt.
Each tool also has its own palette command. Use **Preview** to see the paths before
applying a change. Tools with no options start the preview automatically. Scroll or use
**Page Up** and **Page Down** to review long lists. Editing the options discards the preview.
Pressing Enter in an input only requests a preview. Use the action button to confirm.

| Command | What to do |
| --- | --- |
| **Copy folder differences** | Open two folders. Check the source and destination, reverse them if needed and optionally include newer files. Review the list and choose **Copy**. In a grid this uses the top row. |
| **Batch rename with rules** | Select files, then set a prefix, suffix or literal find and replace. Date and sequence are optional. The extension is preserved. |
| **Find duplicate files** | Scan the folder and optionally its subfolders. Tick copies to recycle or click **Select all but the newest in each group**. Review the selection before confirming. The duplicate finder groups by size and SHA-256 and verifies a surviving file in each group. |
| **Collect files into one folder** | Select one folder or use the current one. Choose an output folder and a preset for spreadsheets, PDFs, documents and slides, or images. You can also enter extensions such as pdf,xlsx. Files in subfolders are copied into one level. Collisions get suffixes such as _1. Originals stay in place. |
| **Organize files by type** | Review the files in the current folder and the proposed category folders. Apply to move them. Subfolders and occupied destinations are skipped. |
| **Export folder list to CSV** | Choose whether to include subfolders. Preview and save the timestamped UTF-8 CSV in the current folder. |
| **Show programs using a file** | On Windows select files or a folder, or leave the selection empty for the current folder. This checks Windows Restart Manager and shows reported names and process IDs. |
| **New Word document** or **New Excel workbook** | Enter a name, preview and create a blank .docx or .xlsx. No Office installation is required. |
| **Copy file names** | Select files or folders. Invoking the command copies their names, one per line. Ctrl+Shift+C copies full paths. |
| **Create audit project folders** | Enter a project folder name or leave it empty for the current folder. Review the numbered Chinese template. Existing directories are kept. |
| **Export PBC inventory** | Choose subfolders and optional SHA-256 checksums. The CSV lists relative paths, sizes, dates, tags and, where readable, PDF page counts or Excel sheet names. |
| **Number working papers** | Select items and choose a prefix (`A1000-`, `PBC-`, `抽凭-`, `J2000-` or `银行回单-`) or type your own. Set the start, padding, separator and optional date. Check the order before applying. |
| **Verify file checksums** | Select two or more files and choose **Preview** to compare their SHA-256 values. To check against a known SHA-256 or MD5, select the file and paste the expected value before previewing. Copy a hash or the report. |
| **Summarize tags** | Review the current folder and descendants grouped by tag. Copy the report or save it as UTF-8 text. |

To inspect an exported CSV or a TSV, select the file, press **Space** and click the grid
button **Preview as a table**. It uses only the text already read for Quick Look. The
preview shows up to 200 rows, 40 columns and 500 characters per cell. Quoted commas and
leading zeroes are preserved. **Show original text** switches back to the scrollable file.

**Copy folder differences** copies missing entries and, if enabled, files more than two
seconds newer than their counterparts. A missing folder is copied as a whole. Existing
folders on both sides are left alone. Nothing is deleted at the destination. The normal
conflict prompts still apply.

Use ordinary filesystem paths for these tools. Scans skip links and Windows reparse points.
Creating audit folders can add to a project that already contains work, so there is no bulk
undo that removes the project tree.

## Features already in Arke before this port

| TSQDir task | How to invoke it today |
| --- | --- |
| Show two folders side by side | Choose **Split into two panes, or back to one** in the palette or use Split in the toolbar. |
| Open a folder beside the current one | Right-click the folder and choose **Open in split pane**, or press Ctrl+T, choose a folder and press Shift+Enter. |
| Switch panes, clone or swap paths | Use Tab or Shift+Tab between file lists, **Switch to the other pane**, **Open this folder in the other pane**, or **Swap the two panes**. |
| Compare directories | Ctrl+Shift+D highlights differences. Ctrl+Shift+S makes navigation follow the other pane. Neither command copies files. |
| Transfer between panes | Select items and press Alt+C to copy or Alt+M to move. Dragging also works. |
| Save and load folder sets | Choose **Workspaces** in the palette. |
| Navigate and view drives | Alt+Left and Alt+Right go back and forward. Alt+Up goes to the parent. Ctrl+L edits the path. Home and the sidebar show drives and favorites. |
| Reveal a file in Windows | Right-click it and choose **Show in Windows File Explorer**. |
| See recent folders | Click the arrow at the end of the path bar, or press Ctrl+L followed by F4 or Alt+Down. This shows up to 20 recent folders in the current pane's menu. Ctrl+T opens Go to folder with recent places. |
| Add favorites | Drag a folder to Favorites or use **Add to favorites** in its menu. |
| Filter the current folder or search below it | Ctrl+F filters. Ctrl+Shift+F searches subfolders. Esc clears the filter. |
| Refresh or show hidden files | F5 refreshes the folder. Ctrl+H toggles hidden items. |
| Fit columns and change view size | Ctrl+Shift+6 selects Details. Ctrl+numpad plus fits all columns. Ctrl+wheel steps between layouts and icon sizes. |
| Preview a file | Select it and press Space. In Quick Look, use Page Up and Page Down for PDFs and slides, and the tabs under a workbook to change sheets. Press Space again or Esc to close. |
| New folder or text file | Ctrl+Shift+N creates a folder. Right-click empty space and choose **New text document** for a file. |
| Rename one or many items | F2. A shared base name on several items gets numbered names. |
| Clipboard, undo, properties | Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste. Ctrl+Shift+C copies the path. Ctrl+Z undoes a supported operation. Alt+Enter opens properties. |
| SHA-256 for one file | Select it, press Alt+Enter, then use **Calculate** and **Copy** in the SHA-256 section. |
| Color labels | Select items and choose **Tags** in the context menu, or drag them to a tag at the lower right. Arke supports several named tags per item. |
| Compress or extract ZIP files | Right-click the selection and choose **Compress to** or right-click an archive and choose **Extract here**. |
| Folder sizes | Choose **Calculate size** for selected folders or enable **Calculate folder sizes** in Settings. |
| Terminal | Choose **Open in Terminal** from the palette in the current folder. |
| Appearance and toolbar customization | Open Settings for theme and display options. Choose **Edit layout** in the palette to arrange controls. |

### Use TSQDir’s audit colors

Select items, right-click or press **Shift+F10**, and choose **Audit status**. Red means *Needs review*, orange *Missing information*, yellow *Important*, green *Final*, blue *Reference* and purple *Archived*. Applying another status replaces the previous audit status. **Clear audit status** leaves personal tags alone. **Ctrl+Z** restores the previous assignment. The menu is available when tags are enabled. The PBC inventory and tag summary use these same tags.

## What the original Arke lacked

The comparison uses TSQDir 3.0's embedded command handlers and the supplied screenshot,
and Arke's commands, menus and settings at the start of the port.

| Area | TSQDir functions missing or only partly covered in that version of Arke |
| --- | --- |
| Layout | Stacked panes, a resizable grid, four columns, full-height Quick Look, Alt+1–4, cloning and refresh-all |
| Pane controls | A compact drive strip in each pane, independent percentage sizing and a movable quick-action bar |
| File processing | Directional copy of missing and newer items, content-based duplicate groups, collecting nested files in one folder, automatic filing by type, CSV export and an on-demand lock check |
| Names and documents | Previewing prefix, suffix, find/replace, date and sequence rules, copying just names and creating blank Word and Excel files |
| Audit | Project folders, PBC inventory with document metadata, working-paper numbering, file checksum verification and tag summaries |
| Window | Pinning above other windows and TSQDir's particular set of transparency, backdrop, tint and scaling controls |

## Remaining differences from TSQDir 3.0

This comparison covers the supplied 3.0 program’s commands, menus, saved fields and screenshot. It distinguishes a missing option from a task that uses different controls.

| TSQDir behavior | What is available in Carol's Explorer |
| --- | --- |
| Read TSQDir’s saved configuration, workspaces, favorites, labels and recent locations | There is no TSQDir importer. Save folder sets again under **Workspaces**. Reapply old labels with **Audit status**. |
| Separate Name, Size and Modified widths in each of the four slots, with a reset to the window width | Column widths are shared or saved by folder. Use **Ctrl+numpad plus** to fit the columns to the visible entries. This does not restore four independent sets of widths. |
| Crystal glass renderer and exact border light effect | Acrylic approximates Crystal. Mica, Mica Alt and solid backgrounds are available. The ten presets use the app’s contrast adjustments. Windows backdrop support determines which transparent surfaces work. |
| A permanent “include subfolders” checkbox beside each filter. TSQDir stops at 2,000 matches. | Click the field and choose **Subfolders**, press **Alt+Down** while typing or use **Ctrl+Shift+F**. Search shows up to 5,000 matches. |
| Ctrl+wheel scales the file list in one pane | **Ctrl+=** and **Ctrl+-** scale the list from 70% to 180% in 10% steps. **Ctrl+0** resets it. Ctrl+wheel changes the view or icon size. |
| Right-click Back for up to 15 recent folders and right-click the toolbar toggle for docking | Open the address bar’s history menu or press **Ctrl+L** then **F4** for up to 20 recent folders. Click the quick toolbar grip to cycle edges or choose an edge from the command palette. |
| Separate quick menus for creating, organizing and auditing files | The lightning bolt opens **File tools**. Use the file menu for **Audit status** and ZIP operations. The palette also lists individual tools. |
| CSV opens in a table and legacy Chinese text is tried as GBK | Press **Space**, then **Preview as a table**. Older text files use the Windows system code page as a fallback, which can differ from GBK. |
| Preselected duplicates and update-newer synchronization | Confirm the files to recycle or use **Select all but the newest in each group**. A tie preserves the first listed path. **Copy folder differences** starts with newer-file replacement off. |
| One undo for organizing a directory by type | The app groups moves by destination. Undo may require one **Ctrl+Z** per category. |
| Lock checks and document metadata | TSQDir checks up to 120 files in a folder. Carol's Explorer checks up to 400 files and 100 folders using Windows process information and Restart Manager. For PBC exports, TSQDir estimates PDF pages from the first 2 MiB. Carol's Explorer parses the page list in readable PDFs up to 50 MiB. The field stays blank for larger or unreadable PDFs. Worksheet names include hidden sheets. |

The new executable stores its data separately from Arke. To move compatible preferences between the two apps, use the settings export and import commands. Saved remote logins remain with the app that stored them. No TSQDir configuration or executable is needed. See the [Windows build and distribution notes](windows-single-binary.md) and the [keyboard guide](keyboard.md).
