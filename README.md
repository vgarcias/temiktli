**English** · [Español](README.es.md)

# Temiktli

A visual HTML and CSS editor for the desktop (Windows, macOS and Linux). Open source under the MIT license.

<img src="logo.jpg" width="260">


## Download

The installers are on the [Releases](https://github.com/vgarcias/temiktli/releases) page. Pick the one for your system; the instructions for each are right below.

> The installers are **not signed**. Your system will show a warning the first time; that is normal for open source projects without a paid certificate.

### Windows
1. Download [`Temiktli-<version>-windows-x64-setup.exe`](https://github.com/vgarcias/temiktli/releases/download/v0.8.4/Temiktli-0.8.4-windows-x64-setup.exe) and open it.
2. SmartScreen will say "Windows protected your PC": click **More info** → **Run anyway**.
3. Windows 11 already includes WebView2. On Windows 10 without it, install the [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

### macOS
1. Download the `.dmg` for your Mac (`arm64` for Apple Silicon, `x64` for Intel) and drag Temiktli to **Applications**.
2. The first time, **right-click → Open**.
3. If macOS says the app is "damaged" or cannot be verified:

   ```
   xattr -cr /Applications/Temiktli.app
   ```

### Linux
- Debian, Ubuntu and derivatives: `sudo apt install ./Temiktli-<version>-linux-x64.deb`.
- Other distributions (if the AppImage is in the release): `chmod +x Temiktli-<version>-linux-x64.AppImage && ./Temiktli-<version>-linux-x64.AppImage`. It needs WebKitGTK 4.1 installed.

### Verify the download
Also download `SHA256SUMS.txt` and run `sha256sum -c SHA256SUMS.txt --ignore-missing` (on macOS, `shasum -a 256 -c SHA256SUMS.txt`).

## Screenshot

<img src="temiktli-01.png" width="400">

## What you can do

- **Edit on the page**: select, type, drag and nest elements on a view of the real page, with the code in sight. Saving keeps your formatting: only what you edited changes, and a page with Windows line endings keeps them, also when you edit it in the code view. A page with mixed line endings ends up with the most common one if you edit it in the code or replace in it. **View → Test width** shows the page at 375, 414, 768, 1024 or 1280 px; the toolbar has a button for mobile, tablet and desktop.
- **Code view** with syntax colors, suggestions, tag closing and **abbreviations with Tab** (`ul>li.item*3`, `nav>a{Home}*2`, `.card`). Under **Edit → Code** and with shortcuts: comment and uncomment (Ctrl+/), duplicate line (Ctrl+D), convert to uppercase or lowercase (Ctrl+Shift+U, Ctrl+U), go to a line (Ctrl+G), select the parent or child tag (Alt+↑, Alt+↓) and balance braces (Ctrl+M). Blocks of HTML, CSS, JavaScript and JSON **fold** with the arrow next to the line number, or with Alt+← and Alt+→ (on a Mac, from the menu); what is hidden is always kept and saved. With the cursor on a tag name, its matching tag is highlighted.
- **Several pages at once**: a single row of tabs holds your pages and the other files you open (stylesheets, scripts…), in the order you opened them. Each page keeps its own selection, scroll position, undo history, template lock and review; the canvas shows the active page and, while a stylesheet's tab is active, keeps showing the last page. A dot marks a tab with unsaved changes; each tab has a close button, and a middle click closes it too. The **+** button opens the New dialog, Ctrl+Tab and Ctrl+Shift+Tab move through the tabs and Ctrl+W closes the active one. Under the tabs, a row of **linked files** lists the stylesheets and scripts the active page links to, and a click opens them (the ones that do not exist show in red). Ctrl+S saves the active tab; **File → Save all** (Ctrl+Alt+S) saves all of them. Closing a tab, or the program, with unsaved changes asks first: one question for everything pending.
- **Other site files in tabs**: besides `.css` stylesheets, you can open, edit and create `.js`, `.mjs`, `.json`, `.xml`, `.svg`, `.less`, `.scss`, `.sass`, `.php`, `.txt` and `.md` files, each with the colors and commands of its language (a `.php` shows HTML and PHP colors, also for blocks inside attributes, `<style>` and `<script>`). In **Files**, one click opens them; an `.svg` is inserted as an image on click and opens as text with **Open in code** (right-click). Saving keeps each file's line endings.
- **Files that are not UTF-8**: files from older sites (Windows-1252, ISO-8859-1, UTF-16 and the other encodings used on the web) open and are saved in their own encoding, which the status bar shows. Temiktli uses the encoding the file declares; without one, Windows-1252. If you type something that does not exist in that encoding, such as an emoji, the file is not saved and a message says which character it is and on which line. **File → Convert to UTF-8** changes the file's encoding and its declaration; it is written when you save.
- **ASP.NET server pages** (`.aspx`, `.ascx`, `.master`): they open as pages, with the canvas and the code view, from Files, Open, Recent and the site search results. You edit their HTML (text, images, links) on the canvas, in Properties and in the DOM panel, and saving does not rewrite the page: directives, `<% … %>` blocks, server controls, the BOM and the line endings stay exactly as they were, and only what you edited changes. Server code is not drawn or run, and it can only be changed in the code view or in the "Content (HTML)" box in Properties, which shows and accepts it as is. `.cs` and `.vb` files open in tabs with their own colors. Limits: server controls do not appear on the canvas or in the DOM tree, and the text inside a control is edited in the code; a content page is shown without its master page's layout and stylesheets, and from the design you can only change what is inside its regions; Clean, Indent and Minify HTML, templates and Preview in browser are not offered on these pages.
- **Styles**: the rules that affect the selected element or **all rules** of each stylesheet, by `@media`. You can add, rename and remove rules and edit their properties, grouped and with a color picker.
- **Site assets**: images, video and audio, scripts, stylesheets, fonts, colors and URLs. One click inserts or copies them.
- **Templates** (`Templates/*.dwt`) with **editable regions**: save a page as a template, create new pages from it and, when you save the template, its pages are updated while keeping their own content. They are left as unsaved tabs for you to review. **Edit → Detach from template** turns a page back into an ordinary one, and **File → Apply template…** moves an existing page into a template: you choose the region that receives its content, and it lists what has no place in the template before applying. **Optional and repeating regions** and template parameters are understood too: new pages evaluate `cond="p"`/`"!p"` and `@@(p)@@`/`@@(_index)@@`, updating keeps each page's parameter values and repeat entries, and those entries and parameters stay locked like the rest of the template. Temiktli has no editor for parameters or entries (change them with another editor), and refuses templates that use other expressions, naming them.
- **Tables** (**Edit → Table**, with a cell selected): insert and delete rows and columns, merge a cell with the one to its right or below, and split it again. Cells that already span several rows or columns are taken into account, and only the affected cells are rewritten. To merge a bigger block, repeat the command. Not available in server pages.
- **Library items** (`Library/*.lbi`): pieces of HTML shared by several pages, such as a footer or a menu. Create one from the selected element (Edit menu) and insert it from Assets → Library. Its copies are locked in the pages; when you save the original, every page and template that uses it is updated and left unsaved for you to review. **Detach** turns a copy back into ordinary HTML.
- **The page as a whole**: **File → Preview in browser** (F12) saves like Ctrl+S and opens the page in your default browser, where its scripts run. **File → Page properties…** changes the title and, in the `body` and `a` rules of the page's first site stylesheet (or of a `<style>` if it links none), the font, background, text and link colors; only what you change is written. **Edit → Externalize JavaScript…** moves the code of the selected `<script>` to a `.js` file in the site (an unsaved tab) and leaves the `<script>` pointing to it.
- **Tables and CSV**: **Insert tags → Table from CSV…** inserts a UTF-8 CSV or TSV file (separated by commas, semicolons or tabs) as a table with its first row as the header. **Edit → Export table to CSV…** saves the selected table as CSV in UTF-8, readable by spreadsheets.
- **Insert**: the panel's Insert section offers the usual tags (Common), a catalog of 127 ready-made pieces in seven groups (HTML, Form, Templates, Grid, Mobile widgets, Interface widgets and PHP) and Favorites, marked with a star; it remembers the category and your favorites. A piece goes where you are working: at the cursor of the code view or into the page tree on the canvas, depending on which of the two you used last. One that wraps (a link, a section) surrounds what you have selected, and the ones that belong in the `<head>` go there. The PHP ones are inserted only in the code view; on the canvas they say so.
- **Snippets**: 69 built-in ones in 10 folders (HTML, CSS, CSS effects, Animations and transitions, JavaScript, PHP, Preprocessor, Responsive design, Grid and Temiktli), plus your own with a folder, a description and the option to wrap the selection. The **Snippets** menu shows the folders as submenus, filters by name or description and previews the code of each one; **New snippet…** and **Edit** open a form in the menu itself.
- **DOM**: the panel's DOM section shows the document tree as `tag#id.class` with shortened text lines. It opens three levels by default and always the ancestors of the selection. Click or press Enter to select an element. Its context menu offers Select, Duplicate, Wrap with `<div>`, Remove tag (keeps the content) and Delete, with the ones that do not apply disabled: elements that must be unique in `<head>` (`title`, `base`, `meta charset`) cannot be duplicated, and Wrap and Remove tag respect valid nesting (they never move a `<title>` out of `<head>` or leave loose `<li>` items). Drag an element to move it before, after or inside another, under the same valid-nesting and template-locking rules as the canvas; if it cannot be dropped there, the status bar says why. It works with the keyboard too.
- **History**: the panel's History section lists "Document opened", the steps taken (the current one marked) and the ones you can redo, dimmed. Click a step to go back to it; the canvas refreshes only once. It includes the steps of the document and of external stylesheets, each with a specific name that also shows in the status bar. If a step cannot be applied, the jump stops and explains why, and that step is not lost from the stack.
- **Preferences** (Ctrl+,): a window of its own, open next to your work, with six sections (General, Code, CSS, View, Panels and Shortcuts). Every change applies and is saved at once. It sets the app theme (like the system, light or dark; it never changes your page) and the accent color, the line ending of new files, the code view (font size, tab, wrapping, line numbers, colors, tag closing, quotes, braces, suggestions and abbreviations), the CSS style, the layout (with an option to put the code first) and which panel sections show. Under General you choose which folders are skipped when reading the site (`node_modules` and `target` by default). It also sets the interface scale (80 to 160%) and the canvas zoom (50 to 150%, also with Ctrl and `+`, `-` or `0`, or Ctrl and the mouse wheel over the canvas); the zoom never touches your page.
- **Properties by element type**: besides its attribute list, Properties shows the usual fields of the selected element: link and target for a link, source, alternative text and size for an image, name, type, required and disabled for form fields, method for a form, width and border for a table, column and row span for a cell, controls and autoplay for video and audio… The link and source fields suggest the site files, and **Classes…** next to the class field adds or removes a class used in the page or its stylesheets. **Format** turns a paragraph into a heading or preformatted text and back, and **+ Row** adds an empty row to a table with the same number of columns. Only the attribute or the tags you change are rewritten; Format and + Row are one undo step each, and are not offered on server pages.
- **F keys**: F8 Files, Ctrl+F2 Insert, Ctrl+F3 Properties, Ctrl+F7 DOM and Shift+F11 Styles take you to that panel section (turning the panel on and showing the section if it was hidden), F4 hides or shows the panel, F5 rereads the site files and reloads the canvas (unsaved changes stay), F1 opens Help, Shift+F9 opens Snippets and F12 previews in the browser. They work from any view; **Help** lists them.
- **Your own shortcuts**: under **Preferences → Shortcuts**, find a command, press **Change** and then the new key combination. If another command already has it, you are told which one and can take it over. Commands without a default key, such as publishing or Git, can have one too. Menus and Help always show the actual key. Copy, paste, undo, Tab, Esc and the arrow keys are fixed.
- **Your own code view**: under **Preferences → Code**, pick a color theme (Temiktli, High contrast or Soft) and change any of its colors, separately for light and dark, with a sample and a warning when one is hard to read. **View → Invisible characters** marks spaces, tabs and line breaks, and highlights non-breaking spaces and zero-width characters; the file does not change.
- **Files into the code**: drag a file from Files or Assets to the code view, or use **Insert into the code** in its context menu. Depending on where it lands, it writes the tag, a `url(…)` or just the path, as one undo step.
- **Paste documents on the page**: with an element selected and nothing copied in Temiktli, Ctrl+V pastes what you copied from another program after it, as clean HTML: headings, bold and italics, links, nested lists and tables with merged cells, also in server pages. Fonts, colors and sizes are left out so your site's styles apply, and images are not pasted: the status bar says how many are missing. Ctrl+Shift+V always pastes just the text.
- **Write and format on the page**: double-click a paragraph, heading, list item or table cell, or select it and press Enter, and write in it even if it already has bold text or links. A small bar turns it into a paragraph or a heading and adds or removes bold (Ctrl+B), italics (Ctrl+I), links (Ctrl+K) and formatting. Enter starts another paragraph or list item, and a new line in a cell. Clicking elsewhere or Ctrl+Enter accepts, Esc cancels and Ctrl+S saves without stopping. Only the block you edit changes in the file. Blocks with server code, form fields, scripts or video are edited in the code view, and the status bar says why. Formatting several paragraphs at once is not available.
- **Find and replace** in the page or across the whole site (pages, stylesheets and the other text files that open in tabs). What is replaced in other files is left unsaved and can be undone; the pages it changes open as tabs. You can also filter by file type or, in pages, by tag and attribute: search only inside a tag, or find the tag itself and set, change or remove an attribute. With filters, you see every file's before and after and choose which ones change.
- **Compare** (File → Compare…): two texts side by side, read-only, with what changed inside each line highlighted: open tabs, what is saved on disk, the copy of the original or any file of the site.
- **Publishing** (File → Publish…): compares the site with your server over SFTP or FTPS and shows what changed on each side before touching anything. Only what you check is uploaded, downloaded or deleted; conflicts and deletions are never checked for you, and what changed after comparing is skipped. A downloaded file keeps a copy of your original first.
- **Connections** (File → Connections…): one or more servers per site. The server's fingerprint is shown the first time and checked every time. Passwords go to the system's password store, never to a file.
- **Git** (File → Git…): changes, staging, commits, branches, history, fetch, pull and push with the Git installed on your computer (2.31 or later). It never forces a push, and discarding keeps a copy first. Cloning and merging diverged branches are left to the terminal.
- **Spell checker** (Preferences, off by default): underlines misspelled words in the code and on the page, with suggestions. No dictionaries are included: copy a Hunspell pair (`.aff` and `.dic`) into the `dictionaries` folder, which Preferences opens for you.
- **Sass and Less**: File → Compile Sass or Less turns the active `.scss`, `.sass` or `.less` tab into the `.css` next to it; it can also run every time you save (Preferences, off by default). Less needs `lessc` installed. A stylesheet that Temiktli did not generate is never overwritten without asking.
- **Review**: validation and accessibility with one-click fixes, **tags that are never closed, are extra or are where HTML does not allow them** (each one with its line: clicking it selects the element or takes the code cursor there), and **checking for broken links** and for pages that nothing links to. The tags of a fragment (an `.ascx`, a content page, an `.html` with neither doctype nor `<html>`) and of a server page with code that can open or close them are not checked; Review says so. **Review whole site** runs the same checks on every page and template at once, grouped by page and including unsaved changes; clicking an issue opens it at its line. Color contrast is only measured document by document.
- **Indent and Minify** (Review menu) work on the active tab: an HTML page (including the CSS in its `<style>` blocks), a CSS, LESS or SCSS sheet, or a JSON file. Only spaces and line breaks change and, when minifying, comments (`/*! … */` ones stay); every value stays written as it was. If the text cannot be read (an unclosed brace, an extra comma in JSON), it is left alone and the status bar says on which line. One undo step reverts it.
- **Files**: create, rename (rewriting the links that point to the file) and send to the Recycle Bin or Trash. A button locates the active page in the tree.
- **Start and resume**: **File → New** offers a blank page and three layouts (basic, two columns and landing page). **File → Recent** remembers the last 12 files along with their site folder, and on startup the tabs of the last session are reopened, with the same one active (the files that no longer exist are skipped, with a notice; a file given on the command line is added as the active tab). If there is nothing to reopen, a start screen offers recent files, New and Open. **File → Revert to saved** discards the document's changes and reads it again from disk.
- **Changes made by other programs**: when you come back to the window, or switch to a tab, Temiktli checks whether another program changed the open files. A tab without unsaved changes is reloaded (Undo brings the previous text back); one with unsaved changes asks whether to reload it or keep yours. Saving never overwrites someone else's version without asking first.
- **Recovering your work**: if Temiktli closes unexpectedly, the next time it offers what was not saved, up to the last few seconds. It comes back as tabs with unsaved changes; your files are not touched until you save.
- **A copy of the original, outside the site**: the first time Temiktli is about to overwrite a file (a page, a stylesheet or any other file it edits), it first saves the original in the backups folder, not next to the file: so nothing extra gets uploaded with the site. **File → Open the backups folder** shows it. See [Copies of the originals](#copies-of-the-originals).

## Your data

Temiktli stores your snippets (`snippets.json`), your settings (`config.json`: language, recent files, and the Insert panel's favorites and last category) the copies of the originals (the `backups` folder) and, while there are unsaved changes, a copy of them (the `recovery` folder) here, along with what was last published (`publish.json`), your dictionaries (`dictionaries`) and the words you added (`spell-personal.txt`). Passwords are not stored here. They are kept when you update or uninstall:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Temiktli` |
| macOS | `~/Library/Application Support/Temiktli` |
| Linux | `$XDG_CONFIG_HOME/Temiktli` or `~/.config/Temiktli` |

### Portable mode

To carry Temiktli and your data together (for example, on a USB drive), create an empty file named `portable.txt` next to the executable, or rename the executable so its name contains "portable" (for example, `Temiktli-portable.exe`). As long as either is true, Temiktli stores `snippets.json`, `config.json` and the `backups` folder in a `data` folder next to the program, instead of in the system folder.

### Copies of the originals

Before overwriting a file for the first time, Temiktli saves its original, byte for byte, in the `backups` folder of its data, repeating the file's full path underneath: the original of `D:\site\css\main.css` ends up in `backups\D\site\css\main.css`. There is one copy per file —the one from before the first save— and later saves do not touch it. To recover it, copy it back to where it was.

- **File → Open the backups folder** opens the backups folder of the site you are in.
- **File → Move the site's .bak copies** moves there the `.bak` files that earlier versions left next to the site's files; the menu says how many are left (in a very large folder, the command shows no number). It asks for a second click that names the folder: the copies in that folder and all its subfolders are moved. It only moves those of files Temiktli edits (`index.html.bak`, `config.php.bak`), not a `data.sql.bak`. While a file keeps its `.bak` next to it, that is still its copy and no other is made. If its file already has a copy in the backups folder, the moved one does not overwrite it: it is placed beside it with `.2` (or `.3`…) at the end of its name.
- The backups folder may contain sensitive files (the original of a `.php` with passwords). It is not part of any site, and Temiktli does not empty it: delete it yourself when you no longer need it.
- If the backups folder cannot take a copy (no permission, for example), Temiktli leaves it next to the file as `.bak` and says so in the status bar.
- Renaming in **Files** with "update links" also saves the original of each closed page or stylesheet it rewrites. If it cannot make the copy anywhere, that file is not rewritten and the status bar says so.

## Updating

Download the installer for the new version and install it over the existing one. There is no automatic update.

## Languages

The interface is available in English, Spanish, French, Portuguese, German, Italian and Polish. It uses the system language; change it under **Preferences → General** (takes effect after a restart). It can also be chosen at startup with `--lang es` or with the `TEMIKTLI_LANG` environment variable.

You can add a language, or correct one of these, with a JSON file in the `languages` folder of Temiktli's data folder (the `data` folder next to the program in portable mode), in the same format as the files in `crates/temiktli-shell/locales`. Keys a file lacks come from the built-in language and then from English. A file with errors is ignored and named in a notice at startup. **Preferences → General** has **Create language template…** (it writes a file ready to translate) and **Open languages folder**.

## Building from source

You need [Rust](https://rustup.rs). On Linux, also: `libwebkit2gtk-4.1-dev` and `libgtk-3-dev`.

```
cargo run -p temiktli-shell --release
cargo test --workspace
```

To build a local installer: `cargo install cargo-packager --locked`, and from `crates/temiktli-shell`: `cargo packager --release`.

To test the interface with automated tools (Windows): in a debug build (`cargo build`), the `TEMIKTLI_DEVTOOLS_PORT=9222` variable opens that WebView2 remote debugging port, which Playwright can connect to with `connectOverCDP`. The released version never opens it.

## Requesting changes

This repository does not accept pull requests. Any change, fix or improvement must be requested through an issue: [Open an issue](https://github.com/vgarcias/temiktli/issues/new).

## License

[MIT](LICENSE)
