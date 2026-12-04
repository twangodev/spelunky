use super::{
    assets::{AssetKind, asset},
    deferred::*,
    mix::*,
};

#[test]
fn music_mute_only_silences_music_resource_routes() {
    assert_eq!(resource_volume(AssetKind::Music, 0.4, 0.7, false), 0.4);
    assert_eq!(resource_volume(AssetKind::Effect, 0.4, 0.7, false), 0.7);
    assert_eq!(resource_volume(AssetKind::Music, 0.4, 0.7, true), 0.0);
    assert_eq!(resource_volume(AssetKind::Effect, 0.4, 0.7, true), 0.7);
}

#[test]
fn source_effect_slider_override_changes_only_the_named_effect() {
    assert_eq!(
        resource_volume_with_override(AssetKind::Effect, 0.4, 0.8, false, Some(0.2)),
        0.2
    );
    assert_eq!(
        resource_volume_with_override(AssetKind::Effect, 0.4, 0.8, false, None),
        0.8
    );
    assert_eq!(
        resource_volume_with_override(AssetKind::Music, 0.4, 0.8, true, Some(0.2)),
        0.0,
        "a named sound override cannot unmute a music resource"
    );
}

#[test]
fn classic_sound_volume_uses_directsound_decibel_attenuation() {
    assert_eq!(source_volume_gain(0.0), 0.0);
    assert!((source_volume_gain(0.2) - 0.0001).abs() < 1e-7);
    assert!((source_volume_gain(0.8) - 0.1).abs() < 1e-6);
    assert_eq!(source_volume_gain(1.0), 1.0);
    assert_eq!(source_volume_gain(f32::NAN), 0.0);
}

#[test]
fn classic_pan_has_a_full_gain_near_channel_and_five_decibel_far_channel() {
    assert_eq!(source_pan_gains(0.0), [1.0, 1.0]);
    assert_eq!(source_pan_gains(-1.0), [1.0, 0.00001]);
    assert_eq!(source_pan_gains(1.0), [0.00001, 1.0]);
    assert_eq!(source_pan_gains(f32::NAN), [1.0, 1.0]);
}

#[test]
fn web_audio_panner_controls_reproduce_directsound_pan_gains() {
    for position in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        let (web_position, compensation) = web_panner_controls(position);
        let angle = (web_position + 1.0) * std::f32::consts::FRAC_PI_4;
        let actual = [angle.cos() * compensation, angle.sin() * compensation];
        let expected = source_pan_gains(position);
        assert!(
            (actual[0] - expected[0]).abs() < 1e-5,
            "{position}: {actual:?}"
        );
        assert!(
            (actual[1] - expected[1]).abs() < 1e-5,
            "{position}: {actual:?}"
        );
    }
}

#[test]
fn rejected_audio_resume_stays_locked_until_a_later_resume_succeeds() {
    let locked = resumed_unlock_state(false, false);
    assert!(!locked, "a rejected resume must not drain queued audio");

    let unlocked = resumed_unlock_state(locked, true);
    assert!(unlocked, "a fulfilled resume opens the playback gate");

    assert!(
        resumed_unlock_state(unlocked, false),
        "a failed redundant resume does not undo a prior successful unlock"
    );
}

#[test]
fn unlocked_decoded_effect_starts_immediately_when_queue_is_empty() {
    assert_eq!(
        effect_schedule(true, true, true, true),
        EffectSchedule::Immediate
    );
}

#[test]
fn effects_defer_until_ready_and_never_overtake_queued_requests() {
    for (context_available, unlocked, buffer_ready, queue_empty) in [
        (false, true, true, true),
        (true, false, true, true),
        (true, true, false, true),
        (true, true, true, false),
    ] {
        assert_eq!(
            effect_schedule(context_available, unlocked, buffer_ready, queue_empty),
            EffectSchedule::Deferred
        );
    }

    let jump = asset("jump").unwrap();
    let whip = asset("whip").unwrap();
    let queued_requests = |queue: std::collections::VecDeque<QueuedEffect>| {
        queue
            .into_iter()
            .map(|request| {
                (
                    request.asset.name,
                    request.position,
                    request.requested_at_ms,
                )
            })
            .collect::<Vec<_>>()
    };
    let mut queue = std::collections::VecDeque::from([QueuedEffect {
        asset: jump,
        position: 0.0,
        requested_at_ms: 10.0,
    }]);
    defer_effect(&mut queue, whip, 0.5, 20.0);
    assert_eq!(
        queued_requests(queue),
        [("jump", 0.0, 10.0), ("whip", 0.5, 20.0)],
    );

    let mut queue = std::collections::VecDeque::new();
    defer_effect(&mut queue, jump, -1.0, 10.0);
    defer_effect(&mut queue, whip, 0.0, 15.0);
    defer_effect(&mut queue, jump, 1.0, 20.0);
    assert_eq!(
        queued_requests(queue),
        [("whip", 0.0, 15.0), ("jump", 1.0, 20.0)],
        "replaying a resource replaces its queued voice with the latest request"
    );
}

#[test]
fn deferred_retrigger_resumes_at_latest_playhead_and_drops_expired_audio() {
    let mut queue = std::collections::VecDeque::new();
    let jump = asset("jump").unwrap();
    defer_effect(&mut queue, jump, 0.0, 100.0);
    defer_effect(&mut queue, jump, 1.0, 250.0);

    let current = queue.front().unwrap();
    assert_eq!(current.position, 1.0);
    assert_eq!(current.requested_at_ms, 250.0);
    assert_eq!(
        pending_effect_offset(0.5, current.requested_at_ms, 400.0),
        Some(0.15)
    );
    assert_eq!(
        pending_effect_offset(0.5, current.requested_at_ms, 800.0),
        None
    );
}
