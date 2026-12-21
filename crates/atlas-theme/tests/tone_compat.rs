//! Port of `test/tone-compat.test.ts`: data from before tones reads as the neutral tone, and a
//! tone always survives a round trip.

use atlas_theme::{Theme, Tone};
use serde::{Deserialize, Serialize};

/// A record as data carries it: the tone may be missing.
#[derive(Debug, Deserialize, Serialize)]
struct Category {
    id: String,
    #[serde(default)]
    tone: Tone,
}

#[test]
fn a_record_without_a_tone_decodes_as_the_neutral_tone() {
    let c: Category = serde_json::from_str(r#"{ "id": "c" }"#).unwrap();
    assert_eq!(c.tone, Tone::Bone);
    assert_eq!(Tone::NEUTRAL, Tone::Bone);
    assert_eq!(Tone::or_neutral(None), Tone::Bone);
    assert_eq!(Tone::or_neutral(Some("teal")), Tone::Bone);
}

#[test]
fn a_record_with_a_tone_keeps_it_and_encoding_always_writes_it() {
    let c: Category = serde_json::from_str(r#"{ "id": "c", "tone": "sage" }"#).unwrap();
    assert_eq!(c.tone, Tone::Sage);
    let out: serde_json::Value = serde_json::to_value(&c).unwrap();
    assert_eq!(out["tone"], "sage");
    let neutral: serde_json::Value = serde_json::to_value(Category {
        id: "n".into(),
        tone: Tone::default(),
    })
    .unwrap();
    assert_eq!(neutral["tone"], "bone");
}

#[test]
fn an_unknown_tone_is_an_error_not_a_guess() {
    assert!(serde_json::from_str::<Category>(r#"{ "id": "c", "tone": "teal" }"#).is_err());
    assert!("teal".parse::<Tone>().is_err());
}

#[test]
fn every_tone_round_trips_its_id_and_has_a_colour_in_every_theme() {
    for tone in Tone::ALL {
        assert_eq!(tone.id().parse::<Tone>(), Ok(tone));
        for theme in Theme::all() {
            assert_eq!(theme.tone(tone), theme.spec().tones.get(tone).to_rune());
            assert_eq!(
                theme.map().tone(tone),
                theme.spec().tones.get(tone).linear()
            );
        }
    }
}
