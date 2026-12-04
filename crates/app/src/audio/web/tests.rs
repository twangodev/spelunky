use super::*;
use crate::audio::mix::resource_volume;

fn pending_audio() -> Audio {
    Audio {
        context: None, // Queue tests do not construct a browser audio device.
        cache: Rc::default(),
        music_urls: HashMap::new(),
        sfx_preload_required: false,
        queued: VecDeque::new(),
        effects: Vec::new(),
        tracks: Vec::new(),
        requested_music: None,
        last_started_music: None,
        failed_stream_music: HashSet::new(),
        mix: PlaybackMix::default(),
        unlocked: Rc::new(Cell::new(false)),
        paused: false,
        shutdown: false,
    }
}

#[test]
fn shutdown_discards_queued_audio_and_rejects_late_decode_completion() {
    let mut audio = pending_audio();
    audio.play("sndJump", 0.0);
    audio.source_music("musTitle", true, true);
    let cache = Rc::clone(&audio.cache);
    cache.borrow_mut().insert("jump", DecodeState::Pending);
    cache.borrow_mut().insert("flame", DecodeState::Failed);
    assert!(!audio.queued.is_empty());
    assert!(audio.requested_music.is_some());

    audio.shutdown();
    assert!(cache.borrow().is_empty());
    finish_decode(&mut cache.borrow_mut(), "jump", None);
    assert!(
        cache.borrow().is_empty(),
        "a decode finishing after shutdown cannot repopulate the cache"
    );
    assert!(audio.queued.is_empty());
    assert!(audio.effects.is_empty());
    assert!(audio.tracks.is_empty());
    assert!(audio.requested_music.is_none());
    assert!(audio.shutdown);

    audio.play("sndJump", 0.0);
    audio.source_music("musTitle", true, true);
    assert!(audio.queued.is_empty());
    assert!(audio.requested_music.is_none());
    audio.shutdown();
}

fn queued_routes(audio: &Audio) -> Vec<(&'static str, f32)> {
    audio
        .queued
        .iter()
        .map(|queued| (queued.asset.name, queued.position))
        .collect()
}

#[test]
fn source_stop_all_cancels_pending_music_in_both_lanes_and_keeps_settings() {
    let mut audio = pending_audio();
    audio.set_volumes(0.2, 0.8);
    audio.set_source_music_frequency("musTitle", 34_100);
    audio.source_music("musTitle", false, false);
    audio.play("sndFlame", 0.0);
    audio.source_music("musCave", true, true);
    assert_eq!(audio.requested_music, Some(("cave", true)));
    audio.stop_music();
    assert!(
        audio
            .queued
            .iter()
            .any(|queued| queued.asset.name == "title")
    );
    audio.source_music("musCave", true, true);
    audio.stop_all_music();
    assert_eq!(queued_routes(&audio), vec![("flame", 0.0)]);
    assert_eq!(audio.requested_music, None);
    assert_eq!(audio.mix.music_frequencies["title"], 34_100);
    assert_eq!(
        resource_volume(
            asset("title").unwrap().kind,
            audio.mix.music_volume,
            audio.mix.effects_volume,
            audio.mix.music_muted
        ),
        0.2
    );
    assert_eq!(
        resource_volume(
            asset("flame").unwrap().kind,
            audio.mix.music_volume,
            audio.mix.effects_volume,
            audio.mix.music_muted
        ),
        0.8
    );
    // Decode completion caches only; explicit later bypass rearms Title.
    audio.source_music("global.musTitle", false, false);
    assert_eq!(
        audio
            .queued
            .back()
            .map(|queued| (queued.asset.name, queued.position)),
        Some(("title", 0.0))
    );
    assert_eq!(audio.requested_music, None);
    audio.set_volumes(0.8, 0.2);
    assert_eq!(
        resource_volume(
            asset("title").unwrap().kind,
            audio.mix.music_volume,
            audio.mix.effects_volume,
            audio.mix.music_muted
        ),
        0.8
    );
    assert_eq!(audio.mix.music_frequencies["title"], 34_100);
}
#[test]
fn literal_music_handle_gates_duplicate_track_requests_and_deduplicates_replays() {
    let mut audio = pending_audio();
    audio.source_music("musTitle", false, false);
    audio.source_music("title.ogg", true, true);
    assert_eq!(
        audio.requested_music, None,
        "pending effect-path music owns resource idle gate"
    );
    audio.source_music("musTitle", false, false);
    assert_eq!(
        audio.queued.len(),
        1,
        "same loaded resource restarts from the most recent request"
    );
    audio.stop_all_music();
    audio.source_music("musTitle", true, true);
    assert_eq!(audio.requested_music, Some(("title", true)));
    audio.source_music("musTitle", false, true);
    assert_eq!(
        audio.requested_music,
        Some(("title", true)),
        "a pending track request blocks duplicate playMusic"
    );
}

#[test]
fn literal_play_restarts_a_pending_same_name_music_handle() {
    let mut audio = pending_audio();
    audio.source_music("musTitle", true, true);
    assert_eq!(audio.requested_music, Some(("title", true)));

    audio.play("musTitle", 0.0);

    assert_eq!(audio.requested_music, None);
    assert_eq!(queued_routes(&audio), [("title", 0.0)]);
}

#[test]
fn latest_music_request_waits_for_retry_and_rearms_after_ending() {
    let mut audio = pending_audio();
    audio.source_music("musTitle", true, true);
    audio.source_music("musCave", false, true);
    assert_eq!(audio.music_request_to_start(), Some(("cave", false)));

    audio.failed_stream_music.insert("cave");
    assert_eq!(audio.music_request_to_start(), None);
    audio.source_music("cave.ogg", true, true);
    assert_eq!(audio.requested_music, Some(("cave", false)));

    // Unlock clears stream rejections before trying the latest request.
    audio.failed_stream_music.clear();
    assert_eq!(audio.music_request_to_start(), Some(("cave", false)));

    // After EOF the start latch outlives the track until an explicit request.
    audio.last_started_music = Some("cave");
    assert_eq!(audio.music_request_to_start(), None);
    audio.source_music("cave.ogg", true, true);
    assert_eq!(audio.music_request_to_start(), Some(("cave", true)));
}

#[test]
fn stop_removes_pending_alias_requests_without_cancelling_other_resources() {
    let mut audio = pending_audio();
    assert!(audio.sfx_preload_ready(), "missing context must fail open");
    audio.sfx_preload_required = true;
    assert!(
        audio.sfx_preload_ready(),
        "context loss must not deadlock the startup gate"
    );
    audio.play("sndBowPull", 0.0);
    audio.play("bowpull.wav", 1.0);
    audio.play("sndFlame", -1.0);
    audio.source_music("musCave", true, true);
    audio.stop_sound("global.sndBowPull");
    audio.stop_sound("BOWPULL.wav");
    assert_eq!(queued_routes(&audio), vec![("flame", -1.0)]);
    assert_eq!(audio.requested_music, Some(("cave", true)));
    // Decode completion can only cache data: a new explicit play is
    // required to enqueue this resource after cancellation.
    audio.play_if_idle("sndBowPull", 0.5);
    assert_eq!(
        audio
            .queued
            .back()
            .map(|queued| (queued.asset.name, queued.position)),
        Some(("bowpull", 0.5))
    );
}

#[test]
fn named_settings_survive_deferred_music_and_effect_requests() {
    let mut audio = pending_audio();
    audio.play("sndDamsel", 1.0);
    audio.set_sound_pan("global.sndDamsel", -1.0);
    // start_effect resolves this stored pan when the queued decode
    // completes, instead of using the earlier camera position.
    assert_eq!(audio.mix.sound_pans["damsel"], -1.0);
    assert_eq!(
        audio
            .queued
            .front()
            .map(|queued| (queued.asset.name, queued.position)),
        Some(("damsel", 1.0))
    );
    audio.set_source_music_frequency("global.musCave", 22_050);
    audio.source_music("cave.ogg", true, true);
    audio.source_music("musCave", true, true);
    assert_eq!(audio.requested_music, Some(("cave", true)));
    assert_eq!(audio.mix.music_frequencies["cave"], 22_050);
    audio.set_source_music_frequency("musCave", 44_100);
    assert_eq!(audio.mix.music_frequencies["cave"], 44_100);
    audio.stop_sound("sndDamsel");
    assert_eq!(audio.mix.sound_pans["damsel"], -1.0);
    assert_eq!(audio.mix.music_frequencies["cave"], 44_100);
}
