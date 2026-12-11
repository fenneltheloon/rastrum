// The multi-file project from Typst: the loader reads included files
// relative to this document.
#import "@local/rastrum:0.1.0": score-document
#score-document(read("score.ras"), loader: path => read(path), paper: "a5")
