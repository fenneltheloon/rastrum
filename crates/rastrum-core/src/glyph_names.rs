// The SMuFL glyphs the engine may draw. build.rs extracts them from Bravura
// (a name Bravura lacks fails the build); a music font the host loads at run
// time supplies the same list (see `glyphs::load`).
//
// Shared by build.rs and the crate with `include!`, so it holds only the list.

pub const GLYPH_NAMES: &[&str] = &[
    // noteheads
    "noteheadDoubleWhole", "noteheadWhole", "noteheadHalf", "noteheadBlack",
    "noteheadXWhole", "noteheadXHalf", "noteheadXBlack", "noteheadCircleX",
    "noteheadTriangleUpBlack", "noteheadTriangleUpHalf", "noteheadTriangleUpWhole",
    "noteheadDiamondBlack", "noteheadDiamondHalf", "noteheadDiamondWhole",
    "noteheadSlashVerticalEnds", "noteheadSlashWhiteHalf", "noteheadSlashWhiteWhole",
    "noteheadParenthesisLeft", "noteheadParenthesisRight",
    // notehead shapes, shape notes and note names in noteheads
    "noteheadTriangleDownWhole", "noteheadTriangleDownHalf", "noteheadTriangleDownBlack",
    "noteheadSquareWhite", "noteheadSquareBlack", "noteheadPlusDoubleWhole",
    "noteheadPlusWhole", "noteheadPlusHalf", "noteheadPlusBlack", "noteheadCircledDoubleWhole",
    "noteheadCircledWhole", "noteheadCircledHalf", "noteheadCircledBlack",
    "noteShapeArrowheadLeftBlack", "noteShapeArrowheadLeftDoubleWhole",
    "noteShapeArrowheadLeftWhite", "noteShapeDiamondBlack", "noteShapeDiamondDoubleWhole",
    "noteShapeDiamondWhite", "noteShapeIsoscelesTriangleBlack",
    "noteShapeIsoscelesTriangleDoubleWhole", "noteShapeIsoscelesTriangleWhite",
    "noteShapeKeystoneBlack", "noteShapeKeystoneDoubleWhole", "noteShapeKeystoneWhite",
    "noteShapeMoonBlack", "noteShapeMoonDoubleWhole", "noteShapeMoonLeftBlack",
    "noteShapeMoonLeftDoubleWhole", "noteShapeMoonLeftWhite", "noteShapeMoonWhite",
    "noteShapeQuarterMoonBlack", "noteShapeQuarterMoonDoubleWhole",
    "noteShapeQuarterMoonWhite", "noteShapeRoundBlack", "noteShapeRoundDoubleWhole",
    "noteShapeRoundWhite", "noteShapeSquareBlack", "noteShapeSquareDoubleWhole",
    "noteShapeSquareWhite", "noteShapeTriangleLeftBlack", "noteShapeTriangleLeftDoubleWhole",
    "noteShapeTriangleLeftWhite", "noteShapeTriangleRightBlack",
    "noteShapeTriangleRightDoubleWhole", "noteShapeTriangleRightWhite",
    "noteShapeTriangleRoundBlack", "noteShapeTriangleRoundDoubleWhole",
    "noteShapeTriangleRoundLeftBlack", "noteShapeTriangleRoundLeftDoubleWhole",
    "noteShapeTriangleRoundLeftWhite", "noteShapeTriangleRoundWhite",
    "noteShapeTriangleUpBlack", "noteShapeTriangleUpDoubleWhole", "noteShapeTriangleUpWhite",
    "noteABlack", "noteAFlatBlack", "noteAFlatHalf", "noteAFlatWhole", "noteAHalf",
    "noteASharpBlack", "noteASharpHalf", "noteASharpWhole", "noteAWhole", "noteBBlack",
    "noteBFlatBlack", "noteBFlatHalf", "noteBFlatWhole", "noteBHalf", "noteBSharpBlack",
    "noteBSharpHalf", "noteBSharpWhole", "noteBWhole", "noteCBlack", "noteCFlatBlack",
    "noteCFlatHalf", "noteCFlatWhole", "noteCHalf", "noteCSharpBlack", "noteCSharpHalf",
    "noteCSharpWhole", "noteCWhole", "noteDBlack", "noteDFlatBlack", "noteDFlatHalf",
    "noteDFlatWhole", "noteDHalf", "noteDSharpBlack", "noteDSharpHalf", "noteDSharpWhole",
    "noteDWhole", "noteDoBlack", "noteDoHalf", "noteDoWhole", "noteEBlack", "noteEFlatBlack",
    "noteEFlatHalf", "noteEFlatWhole", "noteEHalf", "noteESharpBlack", "noteESharpHalf",
    "noteESharpWhole", "noteEWhole", "noteFBlack", "noteFFlatBlack", "noteFFlatHalf",
    "noteFFlatWhole", "noteFHalf", "noteFSharpBlack", "noteFSharpHalf", "noteFSharpWhole",
    "noteFWhole", "noteFaBlack", "noteFaHalf", "noteFaWhole", "noteGBlack", "noteGFlatBlack",
    "noteGFlatHalf", "noteGFlatWhole", "noteGHalf", "noteGSharpBlack", "noteGSharpHalf",
    "noteGSharpWhole", "noteGWhole", "noteHBlack", "noteHHalf", "noteHSharpBlack",
    "noteHSharpHalf", "noteHSharpWhole", "noteHWhole", "noteLaBlack", "noteLaHalf",
    "noteLaWhole", "noteMiBlack", "noteMiHalf", "noteMiWhole", "noteReBlack", "noteReHalf",
    "noteReWhole", "noteSiBlack", "noteSiHalf", "noteSiWhole", "noteSoBlack", "noteSoHalf",
    "noteSoWhole", "noteTiBlack", "noteTiHalf", "noteTiWhole",
    // clefs
    "gClef", "fClef", "cClef", "gClef8vb", "gClef8va", "gClef15ma", "gClef15mb",
    "fClef8vb", "fClef8va", "unpitchedPercussionClef1", "6stringTabClef", "4stringTabClef",
    "gClefChange", "fClefChange", "cClefChange",
    // accidentals
    "accidentalSharp", "accidentalFlat", "accidentalNatural", "accidentalDoubleSharp",
    "accidentalDoubleFlat", "accidentalTripleSharp", "accidentalTripleFlat",
    "accidentalParensLeft", "accidentalParensRight",
    "accidentalQuarterToneSharpStein", "accidentalQuarterToneFlatStein",
    "accidentalThreeQuarterTonesSharpStein", "accidentalNarrowReversedFlat",
    // time signatures
    "timeSig0", "timeSig1", "timeSig2", "timeSig3", "timeSig4", "timeSig5", "timeSig6",
    "timeSig7", "timeSig8", "timeSig9", "timeSigCommon", "timeSigCutCommon", "timeSigX", "timeSigPlus",
    // rests
    "restLonga", "restDoubleWhole", "restWhole", "restHalf", "restQuarter", "rest8th", "rest16th",
    "rest32nd", "rest64th", "rest128th",
    // flags
    "flag8thUp", "flag8thDown", "flag16thUp", "flag16thDown", "flag32ndUp", "flag32ndDown",
    "flag64thUp", "flag64thDown", "flag128thUp", "flag128thDown",
    // dots
    "augmentationDot",
    // articulations
    "articStaccatoAbove", "articStaccatoBelow", "articTenutoAbove", "articTenutoBelow",
    "articAccentAbove", "articAccentBelow", "articMarcatoAbove", "articMarcatoBelow",
    "articStaccatissimoAbove", "articStaccatissimoBelow", "articTenutoStaccatoAbove",
    "articTenutoStaccatoBelow", "articAccentStaccatoAbove", "articAccentStaccatoBelow",
    "articMarcatoStaccatoAbove", "articMarcatoStaccatoBelow",
    "fermataShortAbove", "fermataShortBelow", "fermataLongAbove", "fermataLongBelow",
    "fermataVeryShortAbove", "fermataVeryShortBelow", "fermataVeryLongAbove", "fermataVeryLongBelow",
    "fermataShortHenzeAbove", "fermataShortHenzeBelow", "fermataLongHenzeAbove", "fermataLongHenzeBelow",
    "breathMarkTick", "breathMarkUpbow", "breathMarkSalzedo", "caesuraCurved",
    "caesuraShort", "caesuraSingleStroke", "caesuraThick", "ornamentTurnSlash",
    "accidentalBracketLeft", "accidentalBracketRight",
    "fermataAbove", "fermataBelow", "breathMarkComma", "caesura",
    // ornaments
    "ornamentTrill", "ornamentTurn", "ornamentTurnInverted", "ornamentShortTrill", "ornamentMordent",
    "wiggleTrill",
    // lines made of glyphs, `#line(glyph: …)`
    "wiggleTrillFast", "wiggleTrillFastest", "wiggleTrillSlow", "wiggleTrillSlowest",
    "wiggleVibrato", "wiggleVibratoWide", "wiggleVibratoSmallFast", "wiggleVibratoSmallSlow",
    "wiggleVibratoMediumFast", "wiggleVibratoMediumSlow", "wiggleVibratoLargeFast",
    "wiggleVibratoLargeSlow", "wiggleGlissando", "wiggleArpeggiatoUp", "wiggleArpeggiatoDown",
    "wiggleCircular", "wiggleCircularConstant", "wiggleCircularConstantLarge", "wiggleCircularLarge",
    "wiggleCircularSmall", "wiggleSawtooth", "wiggleSawtoothNarrow", "wiggleSawtoothWide",
    "wiggleSquareWave", "wiggleSquareWaveNarrow", "wiggleSquareWaveWide", "wiggleWavy",
    "wiggleWavyNarrow", "wiggleWavyWide", "wiggleRandom1", "wiggleRandom2", "wiggleRandom3",
    "wiggleRandom4",
    // marks for lines and texts, `#glyph("…")`
    "stringsBowBehindBridge", "stringsBowOnBridge", "stringsBowOnTailpiece", "stringsJeteAbove",
    "stringsFouette", "stringsHalfHarmonic", "stringsMuteOn", "stringsMuteOff",
    "stringsOverpressureDownBow", "stringsOverpressureUpBow", "stringsOverpressureNoDirection",
    "stringsVibratoPulse", "stringsChangeBowDirection", "stringsScrapeCircularClockwise",
    "stringsScrapeCircularCounterclockwise", "stringsScrapeParallelInward",
    "stringsScrapeParallelOutward",
    // dynamics
    "dynamicPiano", "dynamicMezzo", "dynamicForte", "dynamicRinforzando", "dynamicSforzando",
    "dynamicZ", "dynamicNiente",
    // precomposed dynamics, set as one glyph so letters join (see `dynamic_layout` in layout.rs)
    "dynamicPP", "dynamicPPP", "dynamicPPPP", "dynamicPPPPP", "dynamicPPPPPP",
    "dynamicMP", "dynamicMF", "dynamicPF", "dynamicFF", "dynamicFFF", "dynamicFFFF",
    "dynamicFFFFF", "dynamicFFFFFF", "dynamicFortePiano", "dynamicForzando",
    "dynamicSforzando1", "dynamicSforzandoPiano", "dynamicSforzandoPianissimo",
    "dynamicSforzato", "dynamicSforzatoPiano", "dynamicSforzatoFF",
    "dynamicRinforzando1", "dynamicRinforzando2",
    // tuplets
    "tuplet0", "tuplet1", "tuplet2", "tuplet3", "tuplet4", "tuplet5", "tuplet6", "tuplet7",
    "tuplet8", "tuplet9", "tupletColon",
    // brackets & braces
    "brace", "bracketTop", "bracketBottom",
    // repeats & navigation
    "repeatDot", "segno", "coda", "repeat1Bar", "repeat2Bars", "repeat4Bars",
    "repeatBarSlash", "repeatBarUpperDot", "repeatBarLowerDot",
    // octave lines
    "ottavaAlta", "ottavaBassaVb", "quindicesimaAlta", "quindicesimaBassaMb",
    "octaveParensLeft", "octaveParensRight",
    // rhythm slashes
    "noteheadSlashHorizontalEnds",
    // metronome marks
    "metNoteDoubleWhole", "metNoteWhole", "metNoteHalfUp", "metNoteQuarterUp", "metNote8thUp",
    "metNote16thUp", "metAugmentationDot",
    // instrument techniques
    // system dividers
    "systemDivider", "systemDividerLong", "systemDividerExtraLong",
    // harp techniques (`salzedo.rs`)
    "harpSalzedoSlideWithSuppleness", "harpSalzedoOboicFlux", "harpSalzedoThunderEffect",
    "harpSalzedoWhistlingSounds", "harpSalzedoMetallicSounds", "harpSalzedoMetallicSoundsOneString",
    "harpSalzedoTamTamSounds", "harpSalzedoPlayUpperEnd", "harpSalzedoTimpanicSounds",
    "harpSalzedoMuffleTotally", "harpSalzedoFluidicSoundsLeft", "harpSalzedoFluidicSoundsRight",
    "harpSalzedoAeolianAscending", "harpSalzedoAeolianDescending", "harpSalzedoIsolatedSounds",
    "harpSalzedoSnareDrum", "harpSalzedoDampLowStrings", "harpSalzedoDampBothHands",
    "harpSalzedoDampBelow", "harpSalzedoDampAbove", "harpMetalRod", "harpTuningKey",
    "harpTuningKeyHandle", "harpTuningKeyShank", "harpTuningKeyGlissando", "harpStringNoiseStem",
    "harpPedalRaised", "harpPedalCentered", "harpPedalLowered", "harpPedalDivider",
    "keyboardPedalPed", "keyboardPedalUp", "stringsUpBow", "stringsDownBow",
    "accdnPull", "accdnPush", "arrowBlackUp", "arrowBlackDown",
    "stringsThumbPosition", "keyboardPedalToe1", "keyboardPedalToe2", "keyboardPedalHeel1", "keyboardPedalHeel2",
    "stringsHarmonic", "brassMuteClosed", "brassMuteOpen", "pluckedSnapPizzicatoAbove",
    "graceNoteSlashStemUp", "graceNoteSlashStemDown",
    // multi-measure rest
    "restHBarLeft", "restHBarMiddle", "restHBarRight",
    // lyrics
    "lyricsElision",
    // chord symbols
    "csymAccidentalFlat", "csymAccidentalSharp", "csymAccidentalNatural",
    "csymAccidentalDoubleFlat", "csymAccidentalDoubleSharp", "csymDiminished",
    "csymHalfDiminished", "csymAugmented", "csymMajorSeventh", "csymMinor",
    // figured bass
    "figbass0", "figbass1", "figbass2", "figbass3", "figbass4", "figbass5", "figbass6", "figbass7",
    "figbass8", "figbass9", "figbass2Raised", "figbass4Raised", "figbass5Raised1", "figbass5Raised3",
    "figbass6Raised", "figbass7Raised1", "figbass7Diminished", "figbass9Raised", "figbassFlat",
    "figbassDoubleFlat", "figbassNatural", "figbassSharp", "figbassDoubleSharp", "figbassPlus",
    "figbassCombiningRaising", "figbassCombiningLowering", "figbassParensLeft", "figbassParensRight",
    "figbassBracketLeft", "figbassBracketRight",
];
