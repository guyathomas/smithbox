//! The small helpers for names that the tests against the C# application don't call by themselves.

use sb_sound::{file_stem, parse_sound_id, FevFile, SoundId};

#[test]
fn stems_have_no_folder_or_extension() {
    for (path, stem) in [
        ("c107001001.wav", "c107001001"),
        (r"D:\sound/main\c107001001.v2.wav", "c107001001.v2"),
        ("sound.d/c107001001", "c107001001"),
        (".wav", ""),
        ("sound/", ""),
        ("", ""),
    ] {
        assert_eq!(file_stem(path), stem, "{path}");
    }
}

#[test]
fn fmod_names_have_at_least_nine_digits() {
    for (number, name) in [(806100, "s000806100"), (107001001, "s107001001"), (1070010010, "s1070010010")] {
        let id = SoundId { kind: 's', number };
        assert_eq!(id.name(), name);
        assert!(FevFile::is_event_name(name));
        assert_eq!(parse_sound_id(name), Some(id));
    }
}

#[test]
fn other_names_are_no_events() {
    for name in ["", "c10700100", "c10700100100", "C107001001", "c107001001b", "sprj_c1020", "107001001"] {
        assert!(!FevFile::is_event_name(name), "{name}");
    }
}
