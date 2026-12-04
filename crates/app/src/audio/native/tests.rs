use super::*;
use crate::audio::mix::{music_gain, source_volume_gain};

#[test]
fn native_effect_samples_are_predecoded_and_music_stays_streamed() {
    let sources = native_effect_sources();
    assert_eq!(sources.len(), effect_assets().count());
    assert!(!sources.contains_key("title"));

    let mut first_play = sources["explosion"].clone();
    let mut overlapping_play = sources["explosion"].clone();
    let first_sample = first_play.next().expect("explosion sample");
    assert_eq!(overlapping_play.next(), Some(first_sample));
    assert!(sources["explosion"].total_duration().is_some());
}

fn headless_audio() -> Audio {
    Audio {
        stream: None,
        effects: Vec::new(),
        tracks: Vec::new(),
        current: None,
        mix: PlaybackMix::default(),
        paused: false,
        last_update: Instant::now(),
    }
}

fn infinite_effect(mixer: &rodio::mixer::Mixer, name: &'static str) -> Effect {
    let sink = Sink::connect_new(mixer);
    let pan = PanGains::new(0.0);
    sink.append(PanSource::new(
        rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.25; 1024]).repeat_infinite(),
        pan.clone(),
    ));
    Effect {
        asset: asset(name).unwrap(),
        sink,
        pan,
    }
}

fn finite_effect(mixer: &rodio::mixer::Mixer, name: &'static str) -> Effect {
    let sink = Sink::connect_new(mixer);
    let pan = PanGains::new(0.0);
    sink.append(PanSource::new(
        rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.25; 4096]),
        pan.clone(),
    ));
    Effect {
        asset: asset(name).unwrap(),
        sink,
        pan,
    }
}

#[test]
fn native_pan_source_applies_live_directsound_gains() {
    let gains = PanGains::new(0.0);
    let source = rodio::buffer::SamplesBuffer::new(1, 44_100, vec![0.5; 4]);
    let mut source = PanSource::new(source, gains.clone());
    assert_eq!(source.next(), Some(0.5));
    assert_eq!(source.next(), Some(0.5));

    gains.set(-1.0);
    assert_eq!(source.next(), Some(0.5));
    let attenuated = source.next().expect("right channel sample");
    assert!((attenuated - 0.000005).abs() < 1e-8);

    gains.set(1.0);
    assert!((source.next().unwrap() - 0.000005).abs() < 1e-8);
    assert_eq!(source.next(), Some(0.5));

    let gains = PanGains::new(0.0);
    let stereo = rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.25, -0.5, 0.75, -0.125]);
    let mut stereo = PanSource::new(stereo, gains.clone());
    assert_eq!(stereo.next(), Some(0.25));
    assert_eq!(stereo.next(), Some(-0.5));
    gains.set(-1.0);
    assert_eq!(stereo.next(), Some(0.75));
    assert!((stereo.next().unwrap() + 0.00000125).abs() < 1e-8);
}

#[test]
fn named_resource_replay_idle_gate_pan_and_stop_share_music_and_effect_lanes() {
    let (mixer, _output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.start_music_source(
        &mixer,
        "title",
        rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.25; 256]).repeat_infinite(),
    );
    audio.set_sound_pan("musTitle", -1.0);
    assert!((audio.tracks[0].pan.get(0) - 1.0).abs() < 1e-7);
    assert!((audio.tracks[0].pan.get(1) - 0.00001).abs() < 1e-8);

    audio.play_with_mixer(&mixer, "title.ogg", 0.0, true);
    assert!(audio.effects.is_empty(), "idle-gated play sees the track");
    assert_eq!(audio.tracks.len(), 1);

    audio.play_with_mixer(&mixer, "musTitle", 0.0, false);
    assert!(
        audio.tracks.is_empty(),
        "normal replay stops the music handle"
    );
    assert_eq!(audio.effects.len(), 1);
    audio.set_sound_pan("musTitle", 1.0);
    assert!((audio.effects[0].pan.get(0) - 0.00001).abs() < 1e-8);
    assert!((audio.effects[0].pan.get(1) - 1.0).abs() < 1e-7);

    audio.stop_sound("global.musTitle");
    assert!(audio.effects.is_empty());
    assert!(audio.tracks.is_empty());
}

#[test]
fn source_effect_slider_changes_only_jump_for_active_and_future_voices() {
    let (mixer, _output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.effects.push(infinite_effect(&mixer, "jump"));
    audio.effects.push(infinite_effect(&mixer, "flame"));
    audio.set_volumes(0.4, 0.8);
    audio.set_effect_volume("global.sndJump", 0.2);

    assert_eq!(audio.effects[0].sink.volume(), source_volume_gain(0.2));
    assert_eq!(audio.effects[1].sink.volume(), source_volume_gain(0.8));

    audio.play_with_mixer(&mixer, "jump.wav", 0.0, false);
    audio.play_with_mixer(&mixer, "sndFlame", 0.0, false);
    assert_eq!(audio.effects.len(), 2, "each resource has one active voice");
    for effect in &audio.effects {
        if effect.asset.name == "jump" {
            assert_eq!(effect.sink.volume(), source_volume_gain(0.2));
        } else {
            assert_eq!(effect.sink.volume(), source_volume_gain(0.8));
        }
    }
}

#[test]
fn music_mute_keeps_playback_and_effects_running_and_full_pause_is_separate() {
    let (music_mixer, mut music_output) = rodio::mixer::mixer(1, 44_100);
    let (effects_mixer, mut effects_output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.set_volumes(0.2, 0.8);
    audio.start_music_source(
        &music_mixer,
        "cave",
        rodio::buffer::SamplesBuffer::new(1, 44_100, vec![0.25; 2048]),
    );
    audio.tracks[0].gain = 1.0;
    audio.tracks[0].sink.set_volume(music_gain(0.2, false));
    audio.effects.push(finite_effect(&effects_mixer, "cave"));
    audio.effects.push(infinite_effect(&effects_mixer, "flame"));
    audio.set_volumes(0.2, 0.8);
    assert_eq!(audio.tracks[0].sink.volume(), music_gain(0.2, false));
    assert_eq!(audio.effects[0].sink.volume(), source_volume_gain(0.2));
    assert_eq!(audio.effects[1].sink.volume(), source_volume_gain(0.8));

    audio.set_music_muted(true);
    assert_eq!(audio.tracks[0].sink.volume(), 0.0);
    assert_eq!(audio.effects[0].sink.volume(), 0.0);
    assert_eq!(audio.effects[1].sink.volume(), source_volume_gain(0.8));
    assert!(!audio.tracks[0].sink.is_paused());
    assert!(!audio.effects[0].sink.is_paused());
    assert!(!audio.effects[1].sink.is_paused());

    // Consuming the device-free mixer proves both silent music routes
    // still advance to EOF, while the ordinary effect remains audible.
    let _ = music_output.by_ref().take(4096).count();
    let _ = effects_output.by_ref().take(8192).count();
    assert!(audio.tracks[0].sink.empty());
    assert!(audio.effects[0].sink.empty());
    assert!((0..8192).any(|_| effects_output.next().unwrap_or(0.0).abs() > 1e-8));

    audio.pause(true);
    assert!(audio.tracks[0].sink.is_paused());
    assert!(audio.effects.iter().all(|effect| effect.sink.is_paused()));
    audio.pause(false);
    assert!(!audio.paused);
    assert!(audio.mix.music_muted);
    assert!(!audio.tracks[0].sink.is_paused());
    assert!(audio.effects.iter().all(|effect| !effect.sink.is_paused()));

    // While the menu remains open, settings changes affect effects but
    // cannot leak music back in. Resume restores the configured gains.
    audio.set_volumes(0.6, 0.3);
    assert_eq!(audio.tracks[0].sink.volume(), 0.0);
    assert_eq!(audio.effects[0].sink.volume(), 0.0);
    assert_eq!(audio.effects[1].sink.volume(), source_volume_gain(0.3));
    audio.set_music_muted(false);
    assert_eq!(audio.tracks[0].sink.volume(), music_gain(0.6, false));
    assert_eq!(audio.effects[0].sink.volume(), source_volume_gain(0.6));
    assert_eq!(audio.effects[1].sink.volume(), source_volume_gain(0.3));
}

#[test]
fn literal_title_oneshot_uses_music_volume_frequency_and_resource_idle_gate() {
    let (mixer, mut output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.set_volumes(0.2, 0.8);
    audio.set_source_music_frequency("musTitle", 34_100);
    audio.source_music_with_mixer(&mixer, "global.musTitle", false, false);
    audio.play_with_mixer(&mixer, "sndFlame", 0.0, false);
    assert_eq!(audio.effects[0].asset.name, "title");
    assert_eq!(audio.effects[0].sink.volume(), source_volume_gain(0.2));
    assert!((audio.effects[0].sink.speed() - 34_100.0 / 44_100.0).abs() < 1e-6);
    assert_eq!(audio.effects[1].sink.volume(), source_volume_gain(0.8));
    audio.source_music_with_mixer(&mixer, "title.ogg", true, true);
    assert!(
        audio.tracks.is_empty(),
        "literal Title voice blocks gated playMusic"
    );
    audio.source_music_with_mixer(&mixer, "musTitle", false, false);
    assert_eq!(
        audio
            .effects
            .iter()
            .filter(|effect| effect.asset.name == "title")
            .count(),
        1,
        "literal producer is not idle-gated"
    );
    audio.set_volumes(0.8, 0.2);
    audio.set_source_music_frequency("musTitle", 22_050);
    for effect in &audio.effects {
        if effect.asset.name == "title" {
            assert_eq!(effect.sink.volume(), source_volume_gain(0.8));
            assert_eq!(effect.sink.speed(), 0.5);
        } else {
            assert_eq!(effect.sink.volume(), source_volume_gain(0.2));
            assert_eq!(effect.sink.speed(), 1.0);
        }
    }
    // Real decoder EOF proves this literal route is a one-shot.
    let bytes = asset("musTitle").unwrap().bytes;
    let decoder = Decoder::try_from(Cursor::new(bytes)).unwrap();
    let frames = decoder.count();
    for _ in 0..frames.saturating_mul(8).saturating_add(16_384) {
        let _ = output.next();
    }
    assert!(
        audio
            .effects
            .iter()
            .filter(|effect| effect.asset.name == "title")
            .all(|e| e.sink.empty())
    );
    audio.source_music_with_mixer(&mixer, "musTitle", true, true);
    assert_eq!(
        audio.tracks.len(),
        1,
        "actual producer can rearm after resource EOF"
    );
    assert_eq!(audio.tracks[0].sink.speed(), 0.5);
}

#[test]
fn source_music_starts_at_configured_gain_without_fading_existing_tracks() {
    let (mixer, _output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.set_volumes(0.4, 0.8);
    audio.music_with_mixer(&mixer, "title", true);
    audio.tracks[0].gain = 1.0;
    audio.tracks[0].sink.set_volume(music_gain(0.4, false));

    audio.source_music_with_mixer(&mixer, "cave", true, true);

    assert_eq!(audio.tracks.len(), 2);
    assert_eq!(audio.tracks[0].target, 1.0);
    assert_eq!(audio.tracks[1].gain, 1.0);
    assert_eq!(audio.tracks[1].target, 1.0);
    assert_eq!(audio.tracks[1].sink.volume(), music_gain(0.4, false));
}

#[test]
fn stopping_title_music_before_a_room_track_leaves_only_the_room_track() {
    let (mixer, _output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.source_music_with_mixer(&mixer, "musTitle", true, true);
    assert_eq!(
        audio
            .tracks
            .iter()
            .map(|track| track.name)
            .collect::<Vec<_>>(),
        ["title"]
    );

    // The title menu's direct start path must perform the same
    // stopAllMusic boundary as the source player entering xSTART.
    audio.stop_all_music();
    audio.source_music_with_mixer(&mixer, "musLush", true, true);

    assert_eq!(
        audio
            .tracks
            .iter()
            .map(|track| track.name)
            .collect::<Vec<_>>(),
        ["lush"],
        "the outgoing title loop cannot overlap destination music"
    );
}

#[test]
fn source_stop_all_reaches_music_effect_resources_without_changing_f1_stop() {
    let (selected, mut selected_output) = rodio::mixer::mixer(2, 44_100);
    let (other, mut other_output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    for name in spelunky_core::music::RESOURCES {
        audio.effects.push(infinite_effect(&selected, name));
    }
    audio.effects.push(infinite_effect(&other, "flame"));
    audio.set_source_music_frequency("musTitle", 34_100);
    audio.set_volumes(0.2, 0.8);
    audio.stop_music();
    assert_eq!(
        audio.effects.len(),
        9,
        "F1 lane-local stop remains unchanged"
    );
    audio.stop_all_music();
    assert_eq!(audio.effects.len(), 1);
    assert_eq!(audio.effects[0].asset.name, "flame");
    assert_eq!(audio.mix.music_frequencies["title"], 34_100);
    assert_eq!(
        (audio.mix.music_volume, audio.mix.effects_volume),
        (0.2, 0.8)
    );
    for _ in 0..4096 {
        let _ = selected_output.next();
    }
    assert!((0..8192).all(|_| selected_output.next().unwrap_or(0.0).abs() < 1e-8));
    assert!(
        (0..8192).fold(false, |heard, _| other_output.next().unwrap_or(0.0).abs()
            > 1e-8
            || heard)
    );
}

#[test]
fn named_stop_cancels_all_matching_effects_and_preserves_other_lanes() {
    for paused in [false, true] {
        let (selected, mut selected_output) = rodio::mixer::mixer(2, 44_100);
        let (other, mut other_output) = rodio::mixer::mixer(2, 44_100);
        let (music, mut music_output) = rodio::mixer::mixer(1, 44_100);
        let mut audio = headless_audio();
        audio.effects.push(infinite_effect(&selected, "bowpull"));
        audio.effects.push(infinite_effect(&selected, "bowpull"));
        audio.effects.push(infinite_effect(&other, "flame"));
        audio.start_music_source(
            &music,
            "title",
            rodio::buffer::SamplesBuffer::new(1, 44_100, vec![0.25; 1024]).repeat_infinite(),
        );
        audio.tracks[0].sink.set_volume(1.0);
        assert!(selected_output.by_ref().take(2048).any(|v| v > 0.0));
        audio.pause(paused);
        audio.stop_sound("global.sndBowPull");
        audio.stop_sound("BOWPULL.wav");
        audio.stop_sound("unknown");
        assert_eq!(audio.effects.len(), 1);
        assert_eq!(audio.effects[0].asset.name, "flame");
        assert_eq!(audio.tracks.len(), 1);
        assert_eq!(audio.current, Some("title"));
        assert_eq!(audio.paused, paused);
        assert_eq!(
            (audio.mix.music_volume, audio.mix.effects_volume),
            (0.65, 0.8)
        );
        audio.pause(false);
        // Flush the next control-processing block, then prove silence
        // without depending on the mixer's empty-queue EOF policy.
        for _ in 0..2048 {
            selected_output.next();
        }
        assert!((0..8192).all(|_| selected_output.next().unwrap_or(0.0) == 0.0));
        assert!(other_output.by_ref().take(2048).any(|v| v > 0.0));
        assert!(music_output.by_ref().take(2048).any(|v| v > 0.0));
    }
}

#[test]
fn persistent_named_pan_overrides_camera_for_later_alias_plays() {
    let mut audio = headless_audio();
    audio.set_sound_pan("global.sndDamsel", -1.0);
    for alias in ["damsel.wav", "sndDamsel"] {
        let (mixer, mut output) = rodio::mixer::mixer(2, 44_100);
        // The camera would place this voice on the opposite side.
        audio.play_with_mixer(&mixer, alias, 1.0, false);
        let mut energy = [0.0_f64; 2];
        for i in 0..65_536 {
            energy[i % 2] += f64::from(output.next().unwrap_or(0.0).abs());
        }
        assert!(energy[0] > 0.0);
        assert!(
            energy[0] > energy[1] * 8.0,
            "hard-left source pan must dominate the right channel: {energy:?}"
        );
        audio.stop_sound(alias);
    }
    audio.set_sound_pan("sndDamsel", 9.0);
    assert_eq!(audio.mix.sound_pans["damsel"], 1.0);
    audio.set_sound_pan("sndDamsel", f32::NAN);
    assert_eq!(audio.mix.sound_pans["damsel"], 0.0);
    audio.set_sound_pan("missing", -1.0);
    assert_eq!(audio.mix.sound_pans.len(), 1);
}

#[test]
fn frequency_targets_named_music_and_survives_later_starts_and_polling() {
    let (mixer, _output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = headless_audio();
    audio.effects.push(infinite_effect(&mixer, "cave"));
    audio.set_music_frequency("global.musCave", 22_050);
    for name in ["title", "cave", "cave"] {
        audio.start_music_source(
            &mixer,
            name,
            rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.25; 1024]).repeat_infinite(),
        );
    }
    assert_eq!(audio.tracks[0].sink.speed(), 1.0);
    assert_eq!(audio.tracks[1].sink.speed(), 0.5);
    assert_eq!(audio.tracks[2].sink.speed(), 0.5);
    audio.set_music_frequency("CAVE.ogg", 11_025);
    assert_eq!(audio.tracks[0].sink.speed(), 1.0);
    assert_eq!(audio.tracks[1].sink.speed(), 0.25);
    assert_eq!(audio.tracks[2].sink.speed(), 0.25);
    assert_eq!(audio.effects[0].sink.speed(), 1.0);
    audio.music_with_mixer(&mixer, "musCave", true);
    assert_eq!(audio.tracks.len(), 3);
    assert_eq!(audio.tracks[2].sink.speed(), 0.25);
    audio.set_music_frequency("musCave", 0);
    assert_eq!(audio.tracks[2].sink.speed(), 0.25);
    audio.set_music_frequency("missing", 22_050);
    assert_eq!(audio.mix.music_frequencies.len(), 1);
    audio.set_music_frequency("musCave", 44_100);
    assert_eq!(audio.tracks[1].sink.speed(), 1.0);
    assert_eq!(audio.tracks[2].sink.speed(), 1.0);
}

#[test]
fn explicit_stop_ends_all_mixer_tracks_without_fading_or_stopping_effects() {
    for paused in [false, true] {
        let (mixer, mut output) = rodio::mixer::mixer(1, 44_100);
        let tracks = [1.0, 0.0]
            .into_iter()
            .map(|target| {
                let sink = Sink::connect_new(&mixer);
                sink.append(
                    rodio::buffer::SamplesBuffer::new(1, 44_100, vec![0.25; 1024])
                        .repeat_infinite(),
                );
                Track {
                    name: "title",
                    sink,
                    pan: PanGains::new(0.0),
                    gain: 1.0,
                    target,
                }
            })
            .collect();
        let (effects_mixer, mut effects_output) = rodio::mixer::mixer(2, 44_100);
        let effect = Sink::connect_new(&effects_mixer);
        effect.append(
            rodio::buffer::SamplesBuffer::new(2, 44_100, vec![0.1; 1024]).repeat_infinite(),
        );
        let mut audio = Audio {
            stream: None, // No host audio device is required for this test.
            effects: vec![Effect {
                asset: asset("flame").unwrap(),
                sink: effect,
                pan: PanGains::new(0.0),
            }],
            tracks,
            current: Some("title"),
            mix: {
                let mut mix = PlaybackMix::default();
                mix.set_volumes(0.4, 0.7);
                mix
            },
            paused: false,
            last_update: Instant::now(),
        };
        assert!(output.by_ref().take(512).any(|sample| sample > 0.0));
        audio.music("", true);
        assert_eq!(audio.tracks.len(), 2);
        assert!(output.by_ref().take(512).any(|sample| sample > 0.0));
        audio.pause(paused);
        audio.stop_music();
        assert!(audio.tracks.is_empty());
        assert_eq!(audio.current, None);
        assert_eq!(audio.paused, paused);
        assert_eq!(
            (audio.mix.music_volume, audio.mix.effects_volume),
            (0.4, 0.7)
        );
        assert_eq!(audio.effects.len(), 1);
        audio.stop_music(); // Idempotent even after an already silent boundary.
        audio.pause(false);
        audio.update();
        // Rodio applies stop controls on its next audio processing
        // block. Both infinite sources must end, with no 350 ms fade.
        assert!(output.by_ref().take(2048).count() < 2048);
        assert!(
            effects_output
                .by_ref()
                .take(4096)
                .any(|sample| sample > 0.0)
        );
    }
}
#[test]
fn natural_victory_plays_once_while_loop_requests_continue_and_stop_can_rearm() {
    let mut game = spelunky_core::Game::shell(42, spelunky_core::RulesPreset::Classic);
    spelunky_core::ending::begin_custom(&mut game);
    for _ in 0..50 {
        game.step(&spelunky_core::InputFrame::default());
    }
    let ending = game.ending.as_ref().unwrap();
    assert_eq!(ending.music, "musVictory");
    assert!(!ending.music_looping);
    let bytes = asset(&ending.music).unwrap().bytes;
    let decoded = Decoder::try_from(Cursor::new(bytes)).unwrap();
    let channels = usize::from(decoded.channels());
    let sample_rate = decoded.sample_rate() as usize;
    // Drain beyond the actual decoded clip length, adapting to the
    // headless mixer's stereo 44100Hz format. No wall clock sleep.
    let frames = decoded.count() / channels;
    let budget = usize::try_from(frames as u64 * 88_200 / sample_rate as u64 + 16_384).unwrap();
    for looping in [ending.music_looping, true] {
        let (mixer, mut output) = rodio::mixer::mixer(2, 44_100);
        let mut audio = Audio {
            stream: None,
            effects: Vec::new(),
            tracks: Vec::new(),
            current: None,
            mix: PlaybackMix::default(),
            paused: false,
            last_update: Instant::now(),
        };
        audio.music_with_mixer(&mixer, &ending.music, looping);
        // Bypass only wall-clock crossfade progression in this
        // headless fixture; the actual decoder, queue and mixer run.
        audio.tracks[0].gain = 1.0;
        audio.tracks[0].sink.set_volume(audio.mix.music_volume);
        let (consumed, audible) = output
            .by_ref()
            .take(budget)
            .fold((0, false), |(count, audible), sample| {
                (count + 1, audible || sample.abs() > 1e-8)
            });
        assert_eq!(consumed, budget);
        assert!(audible, "the decoded clip must reach the mixer audibly");
        if looping {
            assert!(!audio.tracks[0].sink.empty());
            let tail_audible = (0..4096).fold(false, |audible, _| {
                let sample = output.next().unwrap_or(0.0);
                audible || sample.abs() > 1e-8
            });
            assert!(tail_audible, "looped PCM must continue after the first EOF");
        } else {
            assert!(audio.tracks[0].sink.empty(), "one-shot music must end");
            // A live Sink keeps its empty mixer queue alive with
            // silence; clip completion does not imply mixer EOF.
            assert!(output.by_ref().take(4096).all(|sample| sample == 0.0));
        }
        // Host polling must not replay a completed one-shot.
        audio.update();
        audio.music_with_mixer(&mixer, &ending.music, looping);
        assert_eq!(audio.tracks.len(), 1);
        if !looping {
            assert!(audio.tracks[0].sink.empty());
            assert!(output.by_ref().take(4096).all(|sample| sample == 0.0));
        }
        // Explicit cancellation clears the latch, so the same
        // one-shot can start on a later source request.
        audio.stop_music();
        assert!(output.by_ref().take(2048).count() < 2048);
        audio.music_with_mixer(&mixer, &ending.music, false);
        assert_eq!(audio.tracks.len(), 1);
        audio.tracks[0].gain = 1.0;
        audio.tracks[0].sink.set_volume(audio.mix.music_volume);
        // Match CPAL's fixed sample pump: a pending stereo source
        // can return None for one channel-alignment sample.
        let audible = (0..budget).fold(false, |audible, _| {
            let sample = output.next().unwrap_or(0.0);
            audible || sample.abs() > 1e-8
        });
        assert!(audible, "an explicit stop must rearm audible playback");
        assert!(audio.tracks[0].sink.empty());
        audio.stop_music();
    }
}

#[test]
fn idle_gate_uses_clip_completion_and_normal_replay_restarts_the_resource() {
    let (mixer, mut output) = rodio::mixer::mixer(2, 44_100);
    let mut audio = Audio {
        stream: None,
        effects: Vec::new(),
        tracks: Vec::new(),
        current: None,
        mix: PlaybackMix::default(),
        paused: false,
        last_update: Instant::now(),
    };
    audio.play_with_mixer(&mixer, "sndFlame", 0.0, true);
    assert_eq!(audio.effects.len(), 1);
    for alias in ["flame", "FLAME.wav", "global.sndFlame", "sndFlame"] {
        audio.play_with_mixer(&mixer, alias, 0.0, true);
        assert_eq!(audio.effects.len(), 1, "duplicate {alias}");
    }
    audio.play_with_mixer(&mixer, "global.sndFlame", 0.0, false);
    assert_eq!(audio.effects.len(), 1, "a handle owns a single voice");
    assert!(output.by_ref().take(4096).any(|sample| sample.abs() > 1e-8));
    // Consume decoded audio until the mixer reports actual completion;
    // no simulation-tick duration or fixed retrigger interval is used.
    for _ in 0..88_200 {
        output.next();
        if audio.effects.iter().all(|effect| effect.sink.empty()) {
            break;
        }
    }
    assert!(audio.effects.iter().all(|effect| effect.sink.empty()));
    audio.play_with_mixer(&mixer, "flame.wav", 0.0, true);
    assert_eq!(audio.effects.len(), 1);
    assert_eq!(audio.effects[0].asset.name, "flame");
    assert!(output.by_ref().take(4096).any(|sample| sample.abs() > 1e-8));
}
