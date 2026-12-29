use super::*;
use crate::tae_data::{Animation, Ids, TimeActAssets};
use sb_contract::ProjectType;
use sb_scripts::tae;
use sb_settings::Settings;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    game: String,
    blend: f32,
    events: Vec<Raw>,
    samples: Vec<Sample>,
}
#[derive(Deserialize)]
struct Raw {
    id: i32,
    start: f32,
    end: f32,
    bytes: Vec<u8>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    time: f32,
    assume: bool,
    target: f32,
    speed: f32,
    speed_event: i32,
    masks: String,
    style: i32,
    locations: Vec<u32>,
    hidden: [bool; 2],
    dummies: [Option<i32>; 2],
    turn: f32,
    has_turns: bool,
    opacity: f32,
    layers: Vec<Expected>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expected {
    id: i64,
    time: f32,
    weight: f32,
    one_shot: bool,
}

#[test]
fn frames_match_the_real_game_templates_and_csharp_time_act_simulation() {
    let cases: Vec<Case> =
        serde_json::from_slice(include_bytes!("../../tests/fixtures/playback/simulation.json")).unwrap();
    let text = sb_project::vfs::english();
    let mut settings = Settings::default();
    let mut count = 0;
    for case in cases {
        let game = match case.game.as_str() {
            "ER" => ProjectType::ER,
            "DS1" => ProjectType::DS1,
            "DS3" => ProjectType::DS3,
            "SDT" => ProjectType::SDT,
            game => panic!("{game}"),
        };
        let (assets, warnings) = TimeActAssets::load(game, &settings, &text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let def = assets.def("c1234").unwrap();
        let mut animation = tae::Animation::new(100, tae::AnimMiniHeader::Standard(Default::default()), "");
        animation.events = case.events.into_iter().map(|e| tae::Event::new(e.start, e.end, e.id, 0, e.bytes)).collect();
        let animation = Animation::new(animation, &mut Ids::new(0..100));
        let events = Events::read(&animation, Some(def), false);
        assert_eq!(events.blend_duration(), case.blend);
        if game == ProjectType::ER {
            assert_eq!(events.states(), [15].into());
            assert!(!events.0[0].enabled(&[15].into()));
            let mut gated = events.clone();
            let opacity = gated.0.iter_mut().find(|e| e.kind == 193).unwrap();
            opacity.state = Some(15);
            let mut options = settings.time_act_editor.clone();
            options.TimeActEditor_Sim_State_Info = true;
            assert_eq!(gated.frame(1., 1., &options, &[15].into()).opacity, 1.);
            options.TimeActEditor_Sim_State_Info = false;
            assert_eq!(gated.frame(1., 1., &options, &[15].into()).opacity, 0.);
        }
        for want in case.samples {
            count += 1;
            let options = &mut settings.time_act_editor;
            options.TimeActEditor_Assume_SpEffects = want.assume;
            options.TimeActEditor_Turn_Target_Angle = want.target;
            let got = events.frame(want.time, 1., options, &Default::default());
            assert_eq!(got.speed, want.speed, "{game} at {}", want.time);
            assert_eq!(got.speed_event.unwrap_or_default() as i32 - 1, want.speed_event);
            let masks: String = got
                .masks
                .iter()
                .map(|v| match v {
                    Some(true) => '1',
                    Some(false) => '0',
                    None => '-',
                })
                .collect();
            assert_eq!(masks, want.masks);
            assert_eq!(got.style, want.style);
            assert_eq!(got.locations.iter().map(|n| n - 1).collect::<Vec<_>>(), want.locations);
            assert_eq!(got.hidden, want.hidden);
            assert_eq!(got.dummies, want.dummies);
            assert_eq!(got.turn, want.turn);
            assert_eq!(got.has_turns, want.has_turns);
            assert_eq!(got.opacity, want.opacity);
            let layers = want
                .layers
                .into_iter()
                .map(|l| Layer { animation: l.id, time: l.time, weight: l.weight, one_shot: l.one_shot })
                .collect::<Vec<_>>();
            assert_eq!(got.layers, layers);
        }
    }
    assert_eq!(count, 48);
}

#[test]
fn real_end_of_one_hundred_seconds_is_distinct_from_the_open_ended_placeholder() {
    let mut data = tae::Animation::new(1, tae::AnimMiniHeader::Standard(Default::default()), "");
    data.events.push(tae::Event::new(1.5, 100., 0, 0, vec![]));
    let mut animation = Animation::new(data, &mut Ids::new(0..10));
    assert_eq!(Events::read(&animation, None, false).duration(), 1.5);
    animation.events[0].data.read_end_time_as_placeholder_value = true;
    assert_eq!(Events::read(&animation, None, false).duration(), 100.);
}
