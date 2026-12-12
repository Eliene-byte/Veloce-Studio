//! The page host mode's pure `saveAs` rule. It runs natively even though the rest of
//! the crate is wasm32-only.

#[path = "../../src/hostmode.rs"]
mod rules;

use rules::is_save_as;

#[test]
fn save_as_only_when_the_host_gains_a_new_document_file() {
    // Save of the document the host opened, under its own name — and a Save As back to the
    // file the host already has as the document: it stays the document, so `false`.
    assert!(!is_save_as("/projects/Movie.veloce", Some("/projects/Movie.veloce"), Some("/projects/Movie.veloce")));
    // Save As (the session adopts the written path), and the first Save of an untitled
    // project: the file becomes the document's file, new to the host.
    assert!(is_save_as("/projects/Trailer.veloce", Some("/projects/Movie.veloce"), Some("/projects/Trailer.veloce")));
    assert!(is_save_as("/projects/Untitled.veloce", None, Some("/projects/Untitled.veloce")));
    // Save a Copy, exports, captions, the schema backup: copies; the document's file stays.
    assert!(!is_save_as("/projects/Movie copy.veloce", Some("/projects/Movie.veloce"), Some("/projects/Movie.veloce")));
    assert!(!is_save_as("/exports/trailer.mp4", Some("/projects/Movie.veloce"), Some("/projects/Movie.veloce")));
    assert!(!is_save_as("/exports/captions.srt", None, None));
}
