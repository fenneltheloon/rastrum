#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "The desktop editor")

The Rastrum editor is an application for Windows, macOS and Linux: your
files on the left, the source in the middle and the engraved score on the
right, redrawn as you type. Everything it needs is in it: the engraver, Typst,
the fonts and this documentation. #cross-link("/getting-started/installation.typ", reference: <the-desktop-editor>)[Installation]
has the downloads.

#image("/docs/images/desktop-editor-light.png", alt: "The editor in its light theme: files, the source of a minuet, and its preview with the note at the cursor highlighted")

`rastrum-editor score.ras` opens a file from a terminal, and
`rastrum-editor folder` a folder. Without either, it opens what was open last.

= Files
<files>
#emph[File → Open Folder…] shows a folder in the explorer. A click opens a
file in a tab; a right click offers a new file, a new folder and renaming. A
new score is set up in the
#cross-link("/integration/desktop-editor.typ", reference: <new-scores>)[wizard], starts empty (#emph[File → New Empty Score]),
or comes from a template (#emph[File → New from Template…]): one staff, piano, choir, string quartet, lead sheet or a work in
movements. #kbd[Tab] goes through the title, the composer and the other places
the template leaves open.

A file that another program changes is read again, unless you have changed it
too: then the editor asks which to keep. It never closes with unsaved work
without asking.

#strong[Auto save] works as in VS Code. It is off at first: #emph[File → Auto Save]
turns it on and off, and #emph[Auto save] in the
#cross-link("/integration/desktop-editor.typ", reference: <preferences>)[preferences]
picks when changed files are saved:

#table(
  columns: 3,
  table.header([Auto save], [`autoSave`], [Saves]),
  [Off], [`"off"`], [only when you do],
  [After a delay], [`"afterDelay"`], [once you have typed nothing for a second, or for the time set beside it (`autoSaveDelay`, in milliseconds)],
  [When you leave the code], [`"onFocusChange"`], [when you click outside the code, go to another tab, open a dialog or go to another window],
  [When you leave the window], [`"onWindowChange"`], [when you go to another window],
)

The menu item turns on saving after a delay. With any of the three, closing a tab or the editor saves too, without
a question. Three things still wait for you: a new score, until its first
#emph[Save] gives it a name; a file that another program has changed as well,
until you have chosen which to keep; and a file that was deleted, which only
#emph[Save] brings back.

If the folder is a #cross-link("/guide/multi-file.typ")[project], its
`rastrum.toml` applies: a file that the main file includes is checked and
engraved as the part of the project it is.

= New scores
<new-scores>
#emph[File → New Score…] (#kbd[Ctrl+N]) asks in three steps for what a score
needs, and writes it: one file for a small score, or a whole
#cross-link("/guide/multi-file.typ")[project] in a folder for a large one. An empty file offers the
same in its preview, with #emph[Set Up This Score…].

#image("/docs/images/desktop-editor-wizard.png", alt: "The first step of the wizard: the shorthand of an orchestra, the instruments to add, and the list of players with the second clarinet selected")

#strong[Players.] Click an instrument on the left to add a player, who takes the
usual place in the score. The search finds instruments by any of their names,
and #kbd[Enter] adds the first one found. In the list on the right, #emph[+] adds another
player like that one and #emph[×] takes one out. Click a player to move them up or
down, to give them a name of their own, to make them a soloist, or to
#emph[Add…] other instruments that they #cross-link("/guide/doublings.typ")[change to].

You can also choose an ensemble to start from, or write one in the
#cross-link("/guide/ensembles.typ")[shorthand of orchestras]: `2.2.2.2 - 4.2.3.1 - timp - strings`,
`SATB.pf`, `2vn.va.vc`. The line and the list always say the same, so you can
write most of an ensemble and finish it with the mouse.

#strong[Music.] The title, the composer, the key, the meter, an upbeat, the
tempo, how many empty bars there are, and the movements.

#strong[Layout and files.] More than eight players get a folder with a file for each,
several movements a folder with a file for each movement, and other scores one
file. You can choose otherwise. On the right are the files that will be created. Here
you also set the paper, and for the full score whether players
#cross-link("/layout/condensing.typ")[share staves] and whether it is at concert pitch.
Nothing that exists is ever written over, except an empty file.

= Previews
<previews>
A preview compiles what is in the editor, saved or not. While the score has errors, the last good version
stays, with the first error above it.

- #strong[Click anything] in it to go to the source: a note, a dynamic, a
  slur, the tempo, the title. If it is in another file of the project, that
  file opens.
- #strong[What is written at the cursor] is highlighted in every preview, and
  scrolled into view (#emph[View → Preview Follows the Cursor]).
- #emph[View → Code Follows the Preview] scrolls the code to the system you
  scroll the preview to.
- The menu at the top of each preview picks what it shows: the full score,
  one part score, one of the #cross-link("/layout/parts.typ", reference: <layouts>)[layouts] in the project's
  `rastrum.toml`, or the file as it is.
- `−`, `+` and #emph[Fit] zoom one preview, as the wheel does with #kbd[Ctrl] (#kbd[⌘]) held;
  the shortcuts below zoom all of them.

#strong[Layouts.] The View menu and the buttons at the bottom right choose
between the code only, the code and one preview, the code and two previews,
and only the previews. #emph[Add Preview], beside them, adds as many more as you
like, each with a view of its own: the full score beside the horn
part, say. Up to three stand side by side, or one above the other
(#emph[View → Previews One Above the Other]); more make a grid. Drag the lines
between them to resize them.

#strong[Dark pages.] #emph[View → Dark Pages with the Dark Theme] shows the
music light on dark while the theme is dark, for working at night. Colours keep
their hue. Only the previews change: what you export stays as it is printed.

#image("/docs/images/desktop-editor-night.png", alt: "Four previews in a grid with dark pages: the full score, and the flute, oboe and clarinet parts")

#image("/docs/images/desktop-editor-dark.png", alt: "The editor in its dark theme with two previews: the full score of an orchestral chorale and its flute part")

= Writing
<writing>
- #strong[Completion], with what scores use most at the top, opens as you type `#`, `@` or an argument, and with
  #kbd[Ctrl+Space]: commands, their arguments, instruments, style settings and
  the project's parts. #kbd[Enter] or #kbd[Tab] takes the marked one.
- #strong[Problems] are underlined as you type. Rest the mouse on one for its
  explanation; #emph[View → Problems] lists them all, with a button for each
  #emph[quick fix]. #kbd[F8] goes to the next one.
- #strong[Hover] over a command, a setting or a note for its
  documentation: what the note sounds, where it falls in the bar.
- #strong[Go to definition] (#kbd[F12], or a click with #kbd[Ctrl] or #kbd[⌘]
  held) finds a variable, a part or an included file.
- #emph[Edit → Find and Replace…] marks every match.
- The bar at the bottom shows the part, bar and beat of the cursor.

#strong[Inlay hints] show in the code what Rastrum makes of it. They are not
part of the text: the cursor passes over them, and they are never copied or
saved. The View menu turns each kind on or off:

#table(
  columns: 3,
  table.header([Hint], [Shown], [At first]),
  [#emph[Bar Numbers in the Code]], [`m.5` before the first note of each bar], [on],
  [#emph[Pitches in the Code]], [`F♯4` after each note: its octave, and the accidental the key gives it], [off],
  [#emph[Carried-Over Durations in the Code]], [`8` after a note written without a duration], [off],
)

#image("/docs/images/desktop-editor-hints.png", alt: "Four lines of a minuet with small grey bar numbers before the first note of each bar, and the pitch and duration after each note")

#emph[Preferences] can also number only the first bar on each line, and change
the text before the number. They are the hints of the
#cross-link("/integration/language-server.typ")[language server], with the same
names in the settings file (`inlayHints`).

= Importing
<importing>
#emph[File → Import…] (#kbd[Ctrl+I]) reads a #cross-link("/integration/musicxml.typ", reference: <musicxml-import>)[MusicXML]
or #cross-link("/integration/midi.typ", reference: <midi-import>)[MIDI] file into a new score. So does opening such a file, or
dropping it on the window. The score is not saved until you save it; comments at its top list
what the file has that it does not.

= Exporting
<exporting>
The #emph[Export] button of a preview writes what that preview shows as PDF, SVG,
PNG, #cross-link("/integration/musicxml.typ")[MusicXML], plain or compressed, or #cross-link("/integration/midi.typ")[MIDI].
#emph[File → Export] does so for the first preview.
#emph[Full Score and Parts] writes the full score and every part score, or the layouts that the project lists, to
the project's output folder, as `rastrum build` does.

= Projects for another version
<projects-for-another-version>
A project that is #cross-link("/guide/multi-file.typ", reference: <pinning-the-version>)[pinned] to
another version of Rastrum is checked, engraved and exported by that version. The editor fetches it
when you open the first file, and says so in the bar at the bottom. If it cannot be fetched, the
editor's own version engraves the project, with a warning in the list of problems.

Completion and the documentation shown on hover are always the editor's own, so they may name something that an older
version does not have.

= Preferences
<preferences>
The theme is light, dark, or automatic: as your system is set, changing with
it. The code is set in Noto Sans Mono, which is built in; #emph[Preferences]
lists the other fixed-width fonts on your computer, and sets the size.

#image("/docs/images/desktop-editor-preferences.png", width: 60%, alt: "The preferences, with violet chosen as the accent color")

#strong[The accent color] is that of buttons, ticks, links, selected text and the
box around the note at the cursor. Choose one of the nine, or type your own as
`#rrggbb` or `#rgb`. The theme makes it darker or lighter where it would be hard
to read, so one choice does for the light and the dark theme. The default is the
blue of the layout lines in Rastrum's #cross-link("/design/logo.typ")[logo], and
the logo on the start screen takes the color you choose.

#image("/docs/images/desktop-editor-start.png", alt: "The start screen in the dark theme: the logo, buttons for a new score, a file or a folder, and the templates")

#strong[The background] is the logo's too, behind the code, the files and the
previews alike: its paper (`#F8F7F4`) in the light theme, and that of the
application's icon (`#1D1E21`) in the dark one.

The words and signs in the code have the colors they have in this documentation,
light and dark.

#emph[Auto save] is described under
#cross-link("/integration/desktop-editor.typ", reference: <files>)[Files].

The settings are in `rastrum/editor.json` in your configuration folder:
`~/.config` on Linux, `~/Library/Application Support` on macOS and
`%APPDATA%` on Windows. The scores and fonts it uses are those of the
`rastrum` command: `RASTRUM_FONT_PATHS` and a project's font paths apply.

= Reading this book offline
<offline>
#emph[Help → Documentation] (#kbd[F1]) opens this book in your browser from the
copy that came with the editor, so it works without a connection and matches
your version. An editor built from a checkout uses the copy that
`./install.sh --offline-docs` installs, or else opens the book on GitHub.

= Reporting a bug
<reporting-a-bug>
#emph[Help → Report a Bug…] files a report as an issue in Rastrum's
#link("https://github.com/fenneltheloon/rastrum/issues")[issue tracker]. You
need no GitHub account. Give the bug a title and say what happened, then choose
what the editor adds:

- the page in sight in each preview, as a picture;
- what you last exported (the files, if they are not too large), or why the
  export failed;
- the messages about your score;
- if Rastrum crashed, where in its code;
- the version of the editor, your system and its graphics;
- the source of the score in the tab that shows. It is left out unless you
  tick it.

Anyone can read an issue, so #emph[What will be public] shows the whole report
as you write it, pictures included. In crashes and messages, the folder of your
score is left out and your home folder is written `~`.

#image("/docs/images/desktop-editor-report.png", alt: "The report window: a title, a description, ticks for what to add, and the text and picture that will be public")

#emph[Send Report] files it and gives you the address of the issue, where you
can see what becomes of it. If it cannot be sent, the report stays as it is, to
send again.

If you have a GitHub account, #emph[Use My GitHub] opens the form for a new
issue in your browser instead, filled in, so that GitHub tells you of answers.
A link cannot hold files: drag the pictures from the folder that opens into the
form. A report too long for a link goes on the clipboard, to paste there. An
editor that does not know Rastrum's
#cross-link("/design/bug-reports.typ")[report service] has only this way.

#emph[Similar Issues] looks for reports of the same bug, and
#emph[Copy Report] copies the text. If you close the window, the report is
there when you open it again, until you quit.

#strong[After a crash], the editor offers to report it the next time it starts.
If the engraver fails on a score, the editor stays open, and the red line above
the preview opens the report. The last crash is kept in `crash.json`, beside the
#cross-link("/integration/desktop-editor.typ", reference: <preferences>)[settings], until the editor has told you
about it.

= Keys
<keys>
On macOS, #kbd[⌘] takes the place of #kbd[Ctrl], except in #kbd[Ctrl+Space] and
#kbd[Ctrl+Tab]. The menus list every key.
On macOS and Windows they are the system's own menu bar.

#table(
  columns: 2,
  table.header([Keys], []),
  [#kbd("Ctrl+N"), #kbd("Ctrl+Alt+N"), #kbd("Ctrl+Shift+N")], [new score, new empty score, new from a template],
  [#kbd("Ctrl+O"), #kbd("Ctrl+Shift+O")], [open a file, a folder],
  [#kbd("Ctrl+S"), #kbd("Ctrl+Shift+S"), #kbd("Ctrl+Alt+S")], [save, save as, save all],
  [#kbd("Ctrl+E"), #kbd("Ctrl+Shift+E")], [export a PDF, the full score and parts],
  [#kbd("Ctrl+W"), #kbd("Ctrl+Tab")], [close the tab, go to the next one],
  [#kbd("Ctrl+F"), #kbd("F3"), #kbd("Shift+F3")], [find and replace, next match, previous match],
  [#kbd("Ctrl+Space"), #kbd("Ctrl+.")], [complete, fix the problem at the cursor],
  [#kbd("Ctrl+/")], [comment the lines out or in],
  [#kbd("Ctrl+G"), #kbd("F12")], [go to a line, to the definition],
  [#kbd("F8"), #kbd("Shift+F8")], [next problem, previous problem],
  [#kbd("Ctrl+1"), #kbd("Ctrl+2"), #kbd("Ctrl+3"), #kbd("Ctrl+4")], [code only, one preview, two previews, preview only],
  [#kbd("Ctrl+Shift+P")], [add a preview],
  [#kbd("Ctrl++"), #kbd("Ctrl+-"), #kbd("Ctrl+0")], [zoom the previews in, out, to their width],
  [#kbd("Ctrl+Alt++"), #kbd("Ctrl+Alt+-")], [larger code, smaller code],
  [#kbd("Ctrl+B"), #kbd("Ctrl+Shift+M")], [show or hide the files, the problems],
  [#kbd("Ctrl+,")], [preferences],
  [#kbd("F1")], [documentation],
)
