use super::import::{SampleRef, import, items, level_of, playlist_width};
use super::*;
use crate::content::factory;
use crate::song::{ChannelKind, DrumKit, Event as SongEvent, LaneKind, Song, SynthKind, TimeSig};

/// An FLP of `events` at `ppq`, with the header's channel count.
pub(crate) fn flp(ppq: u16, events: Vec<Event>) -> Vec<u8> {
    let channels = events.iter().filter(|e| e.id == id::CH_NEW).count() as u16;
    let header = [0u16, channels, ppq]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let file = FlpFile {
        chunks: vec![
            Chunk {
                tag: Tag::HEADER,
                body: ChunkBody::Header(Header { raw: header }),
            },
            Chunk {
                tag: Tag::DATA,
                body: ChunkBody::Events(events),
            },
        ],
        trailing: Vec::new(),
    };
    file.to_bytes().unwrap()
}

pub(crate) fn ev(id: u32, value: Value) -> Event {
    Event::new(id, value)
}

pub(crate) fn utf16(s: &str) -> Value {
    let mut v: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    v.extend([0, 0]);
    Value::var(v)
}

/// A 24-byte note record.
pub(crate) fn note(pos: u32, channel: u16, len: u32, key: u16, velocity: u8) -> Vec<u8> {
    let mut r = vec![0u8; 24];
    r[0..4].copy_from_slice(&pos.to_le_bytes());
    r[4..6].copy_from_slice(&0x4000u16.to_le_bytes());
    r[6..8].copy_from_slice(&channel.to_le_bytes());
    r[8..12].copy_from_slice(&len.to_le_bytes());
    r[12..14].copy_from_slice(&key.to_le_bytes());
    r[20] = 64;
    r[21] = velocity;
    r
}

/// A 32-byte playlist record (FL 20 and before): pattern `number` at `pos` for `len`,
/// with its source window as signed ticks (`u32::MAX` means unset).
fn old_item(pos: u32, number: u16, len: u32, window: (u32, u32)) -> Vec<u8> {
    let mut r = vec![0u8; 32];
    r[0..4].copy_from_slice(&pos.to_le_bytes());
    r[4..6].copy_from_slice(&0x5000u16.to_le_bytes());
    r[6..8].copy_from_slice(&(0x5000 + number).to_le_bytes());
    r[8..12].copy_from_slice(&len.to_le_bytes());
    r[12..14].copy_from_slice(&198u16.to_le_bytes());
    r[16..20].copy_from_slice(&[0x78, 0x00, 0x40, 0x00]);
    r[20..24].copy_from_slice(&[0x40, 0x64, 0x80, 0x80]);
    r[24..28].copy_from_slice(&window.0.to_le_bytes());
    r[28..32].copy_from_slice(&window.1.to_le_bytes());
    r
}

/// A playlist record with the common marker and raw source-window words.
fn playlist_item(size: usize, item: u16, len: u32, window: (u32, u32)) -> Vec<u8> {
    let mut r = vec![0u8; size];
    r[4..6].copy_from_slice(&0x5000u16.to_le_bytes());
    r[6..8].copy_from_slice(&item.to_le_bytes());
    r[8..12].copy_from_slice(&len.to_le_bytes());
    r[12..14].copy_from_slice(&499u16.to_le_bytes());
    r[16..20].copy_from_slice(&[0x78, 0x00, 0x40, 0x00]);
    r[20..24].copy_from_slice(&[0x40, 0x64, 0x80, 0x80]);
    r[24..28].copy_from_slice(&window.0.to_le_bytes());
    r[28..32].copy_from_slice(&window.1.to_le_bytes());
    r
}

fn notes(song: &Song, channel: usize) -> Vec<Vec<(u32, u8, f64, u8)>> {
    let lane = &song.channels[channel].lanes[0];
    (lane.clips.iter())
        .map(|c| {
            (c.events.iter())
                .map(|e| match *e {
                    SongEvent::Note {
                        pos,
                        key,
                        len_beats,
                        velocity,
                        ..
                    } => (pos, key, len_beats, velocity),
                    SongEvent::Drum {
                        pos,
                        pad,
                        len_beats,
                        velocity,
                        ..
                    } => (pos, pad, len_beats, velocity),
                    ref other => panic!("{other:?}"),
                })
                .collect()
        })
        .collect()
}

#[test]
fn an_fl_12_project_maps_its_tempo_channels_patterns_playlist_and_effects() {
    // FL 12's encodings: the coarse + fine tempo, the old name event, the level words and the insert byte, UTF-16
    // text, 32-byte playlist records with tick windows, a mixer whose inserts end at 147.
    let bytes = flp(
        96,
        vec![
            ev(id::VERSION, Value::var(b"12.5.1.165\0".to_vec())),
            ev(id::TEMPO_COARSE, Value::U16(140)),
            ev(id::TEMPO_FINE, Value::U16(500)),
            ev(id::TIME_NUM, Value::U8(3)),
            ev(id::TIME_DEN, Value::U8(4)),
            ev(id::TITLE, utf16("Old Song")),
            ev(id::PAT_NEW, Value::U16(1)),
            ev(
                id::PAT_NOTES,
                Value::var([note(0, 0, 48, 60, 100), note(96, 1, 0, 64, 128)].concat()),
            ),
            ev(id::CH_NEW, Value::U16(0)),
            ev(id::CH_TYPE, Value::U8(0)),
            ev(id::CH_NAME_OLD, utf16("Kick")),
            ev(id::SAMPLE_PATH, utf16("kick.wav")),
            ev(id::CH_VOL_WORD, Value::U16(5000)),
            ev(id::CH_PAN_WORD, Value::U16(6400)),
            ev(id::CH_TARGET_BYTE, Value::U8(1)),
            ev(id::CH_NEW, Value::U16(1)),
            ev(id::CH_TYPE, Value::U8(2)),
            ev(id::PLUGIN_NAME, utf16("Sytrus")),
            ev(id::DISPLAY_NAME, utf16("Pad Strings")),
            ev(id::CH_COLOR, Value::U32(0x0000_00FF)),
            ev(
                id::CH_LEVELS,
                Value::var(
                    [0i32, 12800, 0]
                        .iter()
                        .flat_map(|v| v.to_le_bytes())
                        .collect::<Vec<_>>(),
                ),
            ),
            ev(
                id::PLAYLIST,
                Value::var(
                    [
                        old_item(0, 1, 288, (u32::MAX, u32::MAX)),
                        old_item(288, 1, 144, (48, 192)),
                    ]
                    .concat(),
                ),
            ),
            ev(id::MX_FLAGS, Value::var(vec![0; 12])),
            ev(id::MX_OUTPUT, Value::U32(0)),
            ev(id::MX_FLAGS, Value::var(vec![0; 12])),
            ev(id::PLUGIN_NAME, utf16("Fruity Reeverb 2")),
            ev(id::PLUGIN_STATE, Value::var(Vec::new())),
            ev(id::MX_SLOT, Value::U16(0)),
            ev(id::PLUGIN_NAME, utf16("Gross Beat")),
            ev(id::MX_SLOT, Value::U16(1)),
            ev(id::MX_OUTPUT, Value::U32(0)),
        ],
    );
    assert!(check_alignment(&FlpFile::parse(&bytes).unwrap()).is_empty());
    let imported = import(&bytes, factory()).unwrap();
    let song = &imported.song;
    assert_eq!(imported.version, "12.5.1.165");
    assert_eq!((song.title.as_str(), song.tempo_bpm), ("Old Song", 140.5));
    assert_eq!(
        song.time_sig,
        TimeSig {
            subdivision: 4,
            beats_per_bar: 3
        }
    );
    let names: Vec<_> = song.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["MASTER", "Kick", "Pad Strings"]);
    // Half FL's default volume is −6 dB; FL's 100% (12800) is +2.1 dB; pan centre.
    assert_eq!(song.channels[1].params.0[..2], [level_of(5000.0), 0.5]);
    assert!(song.channels[1].params.0[0] < 0.8531 && song.channels[2].params.0[0] > 0.8531);
    assert!(song.channels[2].hue.abs() < 1e-6, "red");
    // The pattern's notes on each channel, at the playlist's places: 96 PPQ to 128, a step note a sixteenth, FL
    // velocity ×2. The second clip shows from half a beat in (its f32 window), for 1.5 beats.
    assert_eq!(
        notes(song, 1),
        [vec![(0, 60, 0.5, 200)], vec![(0, 60, 0.5, 200)]]
    );
    assert_eq!(
        notes(song, 2),
        [vec![(128, 64, 0.25, 254)], vec![(128, 64, 0.25, 254)]]
    );
    let clips = &song.channels[1].lanes[0].clips;
    let shape = |c: &crate::song::Clip| {
        (
            c.start_tick,
            c.visible_len_beats,
            c.loop_len_beats,
            c.offset_beats,
        )
    };
    assert_eq!(
        clips.iter().map(shape).collect::<Vec<_>>(),
        [(0, 3.0, 3.0, 0.0), (384, 1.5, 3.0, 0.5)]
    );
    // The Sampler's sample is the caller's to find; Sytrus plays our closest sound by its channel's name.
    assert_eq!(
        imported.samples,
        [SampleRef {
            channel: 1,
            path: "kick.wav".into(),
            root: 60,
            audio: false,
            zone: None
        }]
    );
    assert_eq!(
        song.channels[2].kind,
        ChannelKind::Synth(SynthKind::SuperSaw)
    );
    // Insert 1's reverb comes along as Lemon Reverb, at its defaults (its state is empty); Gross Beat has no
    // counterpart.
    assert!(
        song.channels[1]
            .rack
            .modules
            .iter()
            .any(|m| m.type_id == honeydew_audio::lemon::REVERB)
    );
    assert_eq!(
        imported.notices,
        [
            "Pad Strings: Sytrus replaced by Warm Blanket",
            "Kick: Fruity Reeverb 2 as Lemon Reverb at its default settings",
            "Kick: Gross Beat dropped"
        ]
    );
}

#[test]
fn flp_import_reuses_samples_and_keeps_unavailable_plugin_state() {
    let plugin = crate::song::plugin::PluginRef {
        format: "vst3".into(),
        id: "00112233445566778899AABBCCDDEEFF".into(),
        name: "Missing Serum".into(),
        vendor: "Test Vendor".into(),
        path: "/missing/Serum.vst3".into(),
        state: std::sync::Arc::from(&b"state"[..]),
        params: Vec::new(),
    };
    let wrapped = super::wrapper::encode(None, &plugin);
    let bytes = flp(
        96,
        vec![
            ev(id::VERSION, Value::var(b"24.2.2.4597\0".to_vec())),
            // A native plugin with a referenced sample: the sample is reusable without the plugin.
            ev(id::CH_NEW, Value::U16(0)),
            ev(id::CH_TYPE, Value::U8(2)),
            ev(id::PLUGIN_NAME, utf16("Missing Native")),
            ev(id::SAMPLE_PATH, utf16("native.wav")),
            // A wrapped plugin whose saved identity and state must survive even when it is not installed.
            ev(id::CH_NEW, Value::U16(1)),
            ev(id::CH_TYPE, Value::U8(2)),
            ev(id::PLUGIN_NAME, utf16("Fruity Wrapper")),
            ev(id::PLUGIN_STATE, Value::var(wrapped)),
            ev(id::DISPLAY_NAME, utf16("Wrapped")),
            // A disabled native plugin has no reusable data and must not be replaced.
            ev(id::CH_NEW, Value::U16(2)),
            ev(id::CH_TYPE, Value::U8(2)),
            ev(id::PLUGIN_NAME, utf16("Disabled Native")),
            ev(id::CH_ENABLED, Value::U8(0)),
        ],
    );
    let imported = import(&bytes, factory()).unwrap();
    assert_eq!(imported.samples.len(), 1);
    assert_eq!(imported.samples[0].channel, 1);
    assert_eq!(imported.samples[0].path, "native.wav");

    // The native plugin did not cause an immediate built-in replacement; its sample is left for the project loader.
    let native = &imported.song.channels[1];
    assert_eq!(native.rack.modules.len(), 1);
    assert_eq!(native.rack.modules[0].type_id, SynthKind::DwSampler.type_id());
    assert!(!imported.notices.iter().any(|n| n.contains("Missing Native")));

    // The wrapped plugin replaces the empty DW placeholder, not the other way around, and keeps its saved state.
    let wrapped_channel = &imported.song.channels[2];
    assert_eq!(wrapped_channel.rack.modules.len(), 1);
    let module = &wrapped_channel.rack.modules[0];
    assert_eq!(module.type_id, crate::song::plugin::PLUGIN_INSTRUMENT);
    let saved = module.file.plugin.as_deref().expect("saved plugin");
    assert_eq!(saved.name, "Missing Serum");
    assert_eq!(&*saved.state, b"state");

    // Disabled does not mean substituted: it stays muted with its empty sampler placeholder.
    let disabled = &imported.song.channels[3];
    assert_eq!(disabled.params.0[2], 1.0);
    assert_eq!(disabled.rack.modules.len(), 1);
    assert_eq!(disabled.rack.modules[0].type_id, SynthKind::DwSampler.type_id());
    assert!(!imported.notices.iter().any(|n| n.contains("replaced by")));
}

#[test]
fn an_exported_song_passes_the_alignment_checks_and_reads_back() {
    let mut song = Song {
        tempo_bpm: 128.0,
        ..Song::default()
    };
    song.add_channel(ChannelKind::Synth(SynthKind::ThreeXOsc));
    song.channels[1].name = "Lead".into();
    let osc = &mut song.channels[1].rack.modules[0].params;
    for (k, v) in [(1, 0.5), (13, 0.75), (19, 0.25), (22, 0.5), (111, 0.5)] {
        osc[k] = v;
    }
    let lead = song.channels[1].lanes[0].add_clip(512, 4.0);
    lead.visible_len_beats = 8.0;
    lead.events = vec![
        SongEvent::Note {
            pos: 0,
            len_beats: 1.0,
            key: 60,
            velocity: 204,
            pan: 127,
            slide: false,
        },
        SongEvent::Note {
            pos: 256,
            len_beats: 0.5,
            key: 67,
            velocity: 100,
            pan: 127,
            slide: true,
        },
    ];
    song.add_channel(ChannelKind::Drums);
    song.channels[2].name = "Beat".into();
    song.channels[2].drum_kit = Some(DrumKit::default_kit());
    let hit = |pos, pad| SongEvent::Drum {
        pos,
        len_beats: 0.25,
        pad,
        velocity: 200,
        pan: 127,
        value: 0x7FFF,
        repeat: 0,
    };
    song.channels[2].lanes[0].add_clip(0, 4.0).events = vec![hit(0, 0), hit(128, 1)];
    song.add_channel(ChannelKind::Synth(SynthKind::MiniSynth));
    song.channels[3].name = "Silent".into();
    song.channels[3].lanes[0].add_clip(0, 4.0).events = vec![SongEvent::Note {
        pos: 0,
        len_beats: 1.0,
        key: 48,
        velocity: 204,
        pan: 127,
        slide: false,
    }];
    let mut cache = crate::sample_cache::SampleCache::default();
    cache.load(&song, &|_| None);
    let out = export::export(&song, &cache, &[]);
    assert!(check_alignment(&FlpFile::parse(&out.flp).unwrap()).is_empty());
    assert_eq!(
        out.samples
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>(),
        ["Beat Kick.wav", "Beat Snare.wav", "Silent.wav"]
    );
    // MiniSynth has none: a Sampler of one note of it.
    assert_eq!(
        out.notices,
        ["Silent: MiniSynth has no .flp counterpart, exported as a sample of one note"]
    );

    let back = import(&out.flp, factory()).unwrap();
    let names: Vec<_> = back.song.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["MASTER", "Lead", "Beat Kick", "Beat Snare", "Silent"]
    );
    assert_eq!(back.song.tempo_bpm, 128.0);
    // 3x Osc's oscillators and filter come back through the `.fst` import.
    let lead = &back.song.channels[1];
    assert_eq!(lead.kind, ChannelKind::Synth(SynthKind::ThreeXOsc));
    for k in [1, 13, 19, 22, 111] {
        assert!(
            (lead.rack.modules[0].params[k] - song.channels[1].rack.modules[0].params[k]).abs()
                < 0.01,
            "{k}"
        );
    }
    // The loop is unrolled over the visible length; keys, lengths, velocities and the slide survive.
    let clip = &lead.lanes[0].clips[0];
    assert_eq!((clip.start_tick, clip.visible_len_beats), (512, 8.0));
    assert_eq!(
        notes(&back.song, 1),
        [vec![
            (0, 60, 1.0, 204),
            (256, 67, 0.5, 100),
            (512, 60, 1.0, 204),
            (768, 67, 0.5, 100)
        ]]
    );
    assert!(matches!(
        clip.events[1],
        SongEvent::Note { slide: true, .. }
    ));
    // Each pad plays from its own Sampler at C5.
    assert_eq!(notes(&back.song, 2), [vec![(0, 60, 0.25, 200)]]);
    assert_eq!(notes(&back.song, 3), [vec![(128, 60, 0.25, 200)]]);
    let paths: Vec<_> = back.samples.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["Beat Kick.wav", "Beat Snare.wav", "Silent.wav"]);
    assert_eq!(back.song.channels[4].lanes[0].kind, LaneKind::Notes);
}

#[test]
fn flp_export_preserves_channel_mute() {
    let mut song = Song::default();
    song.add_channel(ChannelKind::Synth(SynthKind::ThreeXOsc));
    song.channels[1].params.0[2] = 1.0;
    let out = export::export(&song, &crate::sample_cache::SampleCache::default(), &[]);
    let back = import(&out.flp, factory()).unwrap();
    assert_eq!(back.song.channels[1].params.0[2], 1.0);
}

#[test]
fn playlist_width_uses_version_and_marker_and_windows_use_source_type() {
    let records = [
        playlist_item(80, 0x5001, 384, (1, 384)),
        playlist_item(80, 0, 384, ((0.25f32).to_bits(), (-1.0f32).to_bits())),
        playlist_item(80, 0x5001, 384, (u32::MAX, u32::MAX)),
        playlist_item(80, 0x5001, 384, ((-1.0f32).to_bits(), (-1.0f32).to_bits())),
    ];
    let data = records.concat();
    let parsed = items(&data, "25.2.5", Some(7)).unwrap();
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed[0].window, Some((1.0, 384.0)));
    assert_eq!(
        parsed[1].window, None,
        "an unset end hides the whole window"
    );
    assert_eq!(parsed[2].window, None);
    assert_eq!(parsed[3].window, None, "legacy float -1 is also unset");

    // Without a version, the all-record marker still selects 80 rather than
    // the coincidental 32-byte divisibility of this 320-byte payload.
    assert_eq!(items(&data, "", None).unwrap().len(), 4);
}

#[test]
fn playlist_layout_metadata_is_authoritative() {
    assert_eq!(playlist_width("20.8.4", None), Some(32));
    assert_eq!(playlist_width("21.0.0", Some(0)), Some(60));
    assert_eq!(playlist_width("25.2.5", Some(7)), Some(80));
    assert_eq!(playlist_width("26.1.7", Some(15)), Some(88));

    let data = [
        playlist_item(80, 0x5001, 384, (0, 384)),
        playlist_item(80, 0x5001, 384, (0, 384)),
    ]
    .concat();
    assert!(items(&data, "25.2.5", Some(7)).is_some());
    // The same bytes are not silently reinterpreted as 60-byte records when
    // the version or flags select a different layout.
    assert!(items(&data, "21.0.0", Some(0)).is_none());
    assert!(items(&data, "26.1.7", Some(15)).is_none());

    let mut damaged = data.clone();
    damaged[16] = 0;
    assert!(items(&damaged, "25.2.5", Some(7)).is_none());
    let mut damaged = data;
    damaged[18] = 0;
    assert!(items(&damaged, "25.2.5", Some(7)).is_none());
}

#[test]
fn channel_and_pattern_windows_do_not_share_a_float_threshold() {
    let data = [
        playlist_item(80, 0x5001, 384, (1, 2)),
        playlist_item(80, 0, 384, ((0.25f32).to_bits(), (0.5f32).to_bits())),
    ]
    .concat();
    let parsed = items(&data, "25.2.5", Some(7)).unwrap();
    assert_eq!(parsed[0].window, Some((1.0, 2.0)));
    assert_eq!(parsed[1].window, Some((0.25, 0.5)));
}

#[test]
fn extended_event_ids_use_the_native_escape_and_round_trip() {
    let text = "FL Studio 25.2.5.5055.5055\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    assert_eq!(text.len(), 54);
    let mut bytes = vec![0xAC, 0x01, 0x01, 0x00, 0xC0, 0x36];
    bytes.extend_from_slice(&text);
    bytes.extend_from_slice(&[0x25, 0x02]);

    let events = event::EventReader::new(&bytes, 0)
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .map(|(_, event)| event)
        .collect::<Vec<_>>();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].id, 0xC000_0101);
    assert_eq!(events[0].data(), Some(text.as_slice()));
    assert_eq!(events[0].encoded_len(), 60);
    assert_eq!(events[1].id, 37);
    assert_eq!(events[1].value, Value::U8(2));

    let mut encoded = Vec::new();
    for event in &events {
        event.encode_into(&mut encoded);
    }
    assert_eq!(encoded, bytes);
}

#[test]
fn extended_event_ids_support_empty_and_one_byte_payloads() {
    let bytes = [
        0xAC, 0x00, 0x00, 0x00, 0x10, // 0x10000000: no payload
        0x25, 0x02, // the next event must not be consumed
        0xAC, 0x00, 0x01, 0x00, 0x00, 0x7F, // 0x100: one payload byte
    ];
    let events = event::EventReader::new(&bytes, 0)
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .map(|(_, event)| event)
        .collect::<Vec<_>>();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].id, 0x1000_0000);
    assert_eq!(events[0].value, Value::Empty);
    assert_eq!(events[0].encoded_len(), 5);
    assert_eq!(events[1].id, 37);
    assert_eq!(events[2].id, 0x100);
    assert_eq!(events[2].value, Value::U8(0x7F));

    let mut encoded = Vec::new();
    for event in &events {
        event.encode_into(&mut encoded);
    }
    assert_eq!(encoded, bytes);
}

#[test]
fn extended_fixed_width_payloads_round_trip_through_the_container() {
    let events = vec![
        Event::new(0x4000_0000, Value::U16(0x1234)),
        Event::new(0x8000_0000, Value::U32(0x1234_5678)),
        Event::new(0x100, Value::U8(0x7F)),
        Event::new(0x1000_0000, Value::Empty),
    ];
    let file = FlpFile {
        chunks: vec![
            Chunk {
                tag: Tag::HEADER,
                body: ChunkBody::Header(Header { raw: vec![0; 6] }),
            },
            Chunk {
                tag: Tag::DATA,
                body: ChunkBody::Events(events.clone()),
            },
        ],
        trailing: Vec::new(),
    };
    let bytes = file.to_bytes().unwrap();
    let decoded = FlpFile::parse(&bytes).unwrap();
    assert_eq!(
        decoded.events().collect::<Vec<_>>(),
        events.iter().collect::<Vec<_>>()
    );
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
}

#[test]
fn malformed_extended_event_ids_are_reported() {
    let truncated = event::EventReader::new(&[0xAC, 0x01, 0x01], 0)
        .next()
        .unwrap()
        .unwrap_err();
    assert!(matches!(
        truncated,
        error::ReadError::EventOverrun { id: 0xAC, .. }
    ));

    // Three bytes after the escape must not be hidden by reading two legacy
    // events instead of reporting the truncated extended ID.
    let truncated = event::EventReader::new(&[0xAC, 0x01, 0x01, 0x01], 0)
        .next()
        .unwrap()
        .unwrap_err();
    assert!(matches!(
        truncated,
        error::ReadError::EventOverrun { id: 0xAC, .. }
    ));

    let invalid = event::EventReader::new(&[0xAC, 0x9C, 0, 0, 0], 0)
        .next()
        .unwrap()
        .unwrap_err();
    assert!(matches!(
        invalid,
        error::ReadError::InvalidEventId { id: 156, .. }
    ));
}

#[test]
fn real_fl_fixtures_round_trip_and_import() {
    // These are real FL Studio files, not synthetic fixtures. A byte-identical
    // container round trip is useful regression coverage, but is not a native
    // FL Studio load test (see tests/fixtures/flp/README.md).
    let old = include_bytes!("../../tests/fixtures/flp/FL-20.8.4.flp").as_slice();
    let modern = include_bytes!("../../tests/fixtures/flp/FL-25.2.5-features.flp").as_slice();
    let playlist = |file: &FlpFile| {
        let version = String::from_utf8(
            file.events()
                .find(|event| event.id == 199)
                .unwrap()
                .data()
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        let version = version.trim_end_matches('\0');
        let flags = file
            .events()
            .find(|event| event.id == id::PLAYLIST_FIX)
            .and_then(|event| event.int_value());
        let data = file
            .events()
            .find(|event| {
                event.id == id::PLAYLIST && event.data().is_some_and(|data| !data.is_empty())
            })
            .unwrap()
            .data()
            .unwrap();
        items(data, version, flags).unwrap()
    };

    for bytes in [old, modern] {
        let file = FlpFile::parse(bytes).unwrap();
        assert_eq!(file.to_bytes().unwrap(), bytes);
        let imported = import(bytes, factory()).unwrap();
        assert!(!imported.song.channels.is_empty());
    }

    let old_file = FlpFile::parse(old).unwrap();
    let old_playlist = playlist(&old_file);
    assert_eq!(old_playlist.len(), 22);
    assert_eq!(old_playlist[0].window, None);
    assert_eq!(old_playlist[3].window, Some((0.0, 1536.0)));
    assert_eq!(old_playlist[1].window, None);

    let modern_file = FlpFile::parse(modern).unwrap();
    assert!(modern_file.events().any(|event| event.id == 0xC000_0101));
    assert!(
        modern_file
            .events()
            .any(|event| event.id == id::PLAYLIST_FIX)
    );
    let modern_playlist = playlist(&modern_file);
    assert_eq!(modern_playlist.len(), 4);
    assert_eq!(modern_playlist[0].window, Some((0.0, 384.0)));
    assert_eq!(modern_playlist[1].window, None);
    assert!(modern_playlist[3].muted);
}
