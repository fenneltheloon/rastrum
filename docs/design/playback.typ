#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Playback (proposal)")

Playback controls in the editor, sounding through NotePerformer, MuseSounds,
or VST3 libraries such as those that come with Dorico or Sibelius, were asked
for with the editor toolkit. This page is the research and the proposed
design. The performance (stage 1) is built as far as the
#cross-link("/integration/midi.typ")[MIDI export] uses it; the player and the controls are not.
It is tracked as an issue.

= What can be used, and how
<what-can-be-used-and-how>
#table(
  columns: 3,
  table.header([Sound source], [Can Rastrum drive it?], [Why]),
  [#strong[VST3 instruments] (HALion Sonic and Iconica Sketch from Dorico, BBC Symphony Orchestra Discover, Spitfire LABS, Kontakt, …)],
  [#strong[Yes]],
  [Steinberg released the VST 3 SDK under the MIT licence with version 3.8 on 29 October 2025, so an open-source program may host VST3 plugins. A library's own licence still applies (most need their maker's activation, which works in any host).],
  [#strong[CLAP instruments]],
  [#strong[Yes]],
  [An open (MIT) plugin standard, simpler to host than VST3.],
  [#strong[SoundFonts (SF2/SF3)]],
  [#strong[Yes]],
  [Free General MIDI banks (MuseScore General, FluidR3) can ship with Rastrum or be downloaded; a pure-Rust synthesizer plays them. The zero-setup default.],
  [#strong[NotePerformer]],
  [#strong[Not directly]],
  [NotePerformer is a plugin for Dorico, Sibelius and Finale; it reads ahead of the playhead through integrations Wallander builds with each program, and publishes no interface for other programs. It cannot be driven as an ordinary VST3 instrument. NotePerformer 5.0.1 (10 May 2025) also removed hosting of third-party VST3 libraries. Using it would need Wallander's cooperation: worth asking once playback exists. Until then, export MusicXML and play it in Dorico or Sibelius.],
  [#strong[MuseSounds]],
  [#strong[No]],
  [MuseSounds are installed by Muse Hub (or Muse Sounds Manager on Linux) and play only inside MuseScore Studio; they are not plugins, and there is no documented way for other programs to use them. Export MusicXML and open it in MuseScore Studio.],
  [#strong[Sibelius Sounds]],
  [#strong[No]],
  [They play in Sibelius's own sound engine, not as plugins.],
  [#strong[A DAW or notation program]],
  [#strong[Yes, by MIDI]],
  [Send MIDI to a virtual MIDI port (IAC on macOS, loopMIDI on Windows, ALSA on Linux), and any program with any instrument (NotePerformer in a notation program included, as far as that program takes MIDI input) plays it.],
)

= Proposed design
<proposed-design>
Playback is three parts, built in this order, each useful alone.

== 1. The performance
<1-the-performance>
A new phase after evaluation turns the score into a #strong[performance]: notes
with start and end times in seconds (from the tempo marks, ritardandos and
fermatas), velocities and controller curves (from dynamics and hairpins:
velocity for the attack, CC1/CC11 for the swell), articulations (staccato
shortens, tenuto holds, accents add velocity), repeats and voltas unrolled,
and the source position of each note. Which channel and which sound each part
gets comes from its instrument, with #strong[expression maps] (as Dorico calls
them) that say how a library plays each technique: a keyswitch for #emph[pizz.],
a CC for mutes. The performance is plain data, memoized like the other
phases, and tested on its own.

Output at this stage: `rastrum compile score.ras -o score.mid` (a Standard MIDI
File). Its times are in beats, with the tempos beside them. Still to come:
_ritardandos_, slides and bends, expression maps, and the source position of each note.
NotePerformer and MuseSounds users already have a path through Dorico, Sibelius
or MuseScore with the #cross-link("/integration/musicxml.typ")[MusicXML export].

== 2. The player
<2-the-player>
A player program, `rastrum play`, runs the performance in real time:

- audio output with a cross-platform audio crate (`cpal`);
- #strong[backends]: the built-in SoundFont synthesizer (`rustysynth`, MIT) by
  default; VST3 and CLAP plugin hosting for the user's own libraries (VST3
  bindings for Rust exist; CLAP has `clack`); MIDI out to a virtual port
  (`midir`) for everything else;
- a per-project #strong[sound setup] in `rastrum.toml`: which backend and which
  plugin or bank each instrument uses, the plugin's saved state, the
  expression map;
- plugin editors opened in their own windows, so libraries can be set up as
  in a DAW.

The player is a separate process from the language server: plugins load
native code that can crash, and audio needs its own real-time thread. The
language server starts it and talks to it over a local socket.

== 3. In the editor
<3-in-the-editor>
The language server gets `rastrum.play`, `rastrum.pause`, `rastrum.stop`
and `rastrum.seek` (to the note at the cursor, or a bar). While playing:

- the preview shows a moving playhead (the source map already knows where
  each note is drawn) and scrolls to follow it;
- the editor's cursor can follow the playhead (`$/rastrum/playhead`
  notifications, like the preview's highlight);
- the VS Code extension adds play, pause and stop buttons to the title bar
  and the preview's toolbar, and a status bar item with the bar and beat;
  Neovim and Emacs get commands.

= Risks
<risks>
- #strong[Plugin hosting] is the most work: VST3 is a large interface, plugins
  differ in what they expect of a host, and plugin editors need native
  windows on three systems. CLAP and SoundFonts first, VST3 after, keeps
  playback useful early.
- #strong[Realism.] Without NotePerformer, realistic playback depends on the
  expression maps and on the libraries' quality; the SoundFont default will
  sound like General MIDI.
- #strong[Licences.] The VST3 SDK is MIT now, so Rastrum's Apache-2.0 licence is
  compatible. A SoundFont bundled with Rastrum must have a licence that allows
  redistribution (MuseScore General is MIT).

= Sources
<sources>
- Steinberg, #link("https://ocl-steinberg-live.steinberg.net/_storage/asset/819253/storage/master/Press%20Release%20-%202025-10-29%20-%20VST%203.8%20-%20EN.pdf")[VST 3.8 press release] (29 October 2025: the VST 3 SDK under the MIT licence).
- Scoring Notes, #link("https://www.scoringnotes.com/news/noteperformer-reverses-course/")[NotePerformer reverses course, drops support for third-party VST3 instruments] (May 2025).
- MuseScore Studio handbook, #link("https://handbook.musescore.org/sound-and-playback/musesounds")[MuseSounds].
