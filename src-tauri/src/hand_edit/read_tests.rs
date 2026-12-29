//! The three readers, on files as Premiere, Final Cut, OTIO's adapters and the app's own
//! hand-off write them.
use super::*;
use crate::export::handoff::{Handoff, Lane, Piece as HPiece, Source};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../test/fixtures/hand-edit")
        .join(name)
}

fn sound<'a>(edit: &'a Edit, track: &str) -> Vec<&'a super::Piece> {
    edit.pieces
        .iter()
        .filter(|p| p.kind == Kind::Sound && p.track == track)
        .collect()
}

#[test]
fn premiere_xml_gives_cuts_files_and_levels() {
    let edit = read(&fixture("premiere.xml")).unwrap();
    assert_eq!(edit.format, Format::Fcp7Xml);
    assert_eq!(edit.name, "Hand edit");
    let pictures: Vec<_> = edit
        .pieces
        .iter()
        .filter(|p| p.kind == Kind::Picture)
        .map(|p| (p.start_us, p.duration_us, p.from_us))
        .collect();
    assert_eq!(
        pictures,
        vec![(0, 3_000_000, 1_000_000), (3_000_000, 7_000_000, 5_000_000)]
    );
    // Premiere writes the level as a gain: 1.41254 is +3 dB, 0.1 is -20 dB.
    let voice = sound(&edit, "A1");
    assert!((voice[0].gain_db.unwrap() - 3.0).abs() < 0.01);
    assert_eq!(voice[0].file.as_deref(), Some("file:///C:/Videos/take.mp4"));
    let music = sound(&edit, "A2");
    assert!((music[0].gain_db.unwrap() + 20.0).abs() < 0.01);
    let m = measure(&edit);
    assert_eq!(m.jump_cuts, 1);
    assert_eq!(m.removed_us, vec![1_000_000]);
    assert_eq!(m.sound[0].role, Some(Role::Voice));
    assert_eq!(m.sound[1].role, Some(Role::Music));
}

#[test]
fn a_transition_puts_the_cut_in_its_middle() {
    let edit = read(&fixture("transition.xml")).unwrap();
    let pictures: Vec<_> = edit
        .pieces
        .iter()
        .map(|p| (p.start_us, p.duration_us, p.from_us))
        .collect();
    // As OpenTimelineIO's own adapter reads it: the cut at frame 90, the second clip from 150.
    assert_eq!(
        pictures,
        vec![(0, 3_000_000, 1_000_000), (3_000_000, 7_000_000, 5_000_000)]
    );
}

#[test]
fn otio_from_premiere_reads_the_same_as_the_xml() {
    // premiere.otio is premiere.xml through OpenTimelineIO 0.18's fcp_xml adapter.
    let xml = read(&fixture("premiere.xml")).unwrap();
    let otio = read(&fixture("premiere.otio")).unwrap();
    assert_eq!(otio.format, Format::Otio);
    let key = |e: &Edit| {
        e.pieces
            .iter()
            .map(|p| {
                (
                    p.kind,
                    p.start_us,
                    p.duration_us,
                    p.from_us,
                    p.file.as_deref().map(file_key),
                    p.gain_db.map(|g| (g * 10.0).round() as i64),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(key(&otio), key(&xml));
}

const FINAL_CUT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE fcpxml>
<fcpxml version="1.11">
  <resources>
    <format id="r1" frameDuration="1/25s" width="1920" height="1080"/>
    <asset id="r2" name="take" start="3600s" duration="600s" hasVideo="1" hasAudio="1" format="r1">
      <media-rep kind="original-media" src="file:///Users/g/Movies/take.mov"/>
    </asset>
    <asset id="r3" name="song" start="0s" duration="200s" hasAudio="1">
      <media-rep kind="original-media" src="file:///Users/g/Music/song.m4a"/>
    </asset>
    <effect id="r4" name="Basic Title"/>
  </resources>
  <library>
    <event name="Day 1">
      <project name="Tutorial cut">
        <sequence format="r1" duration="20s" tcStart="3600s">
          <spine>
            <asset-clip ref="r2" offset="3600s" name="take" start="3602s" duration="8s" audioRole="dialogue">
              <adjust-volume amount="2dB"/>
              <asset-clip ref="r3" lane="-1" offset="3604s" name="song" start="10s" duration="18s" audioRole="music.music-1">
                <adjust-volume amount="-16dB"/>
              </asset-clip>
              <title ref="r4" lane="1" offset="3605s" name="Lower third" start="0s" duration="3s"/>
              <marker start="3606s" duration="1/25s" value="Intro"/>
            </asset-clip>
            <asset-clip ref="r2" offset="3608s" name="take" start="3611s" duration="12s" audioRole="dialogue">
              <timeMap>
                <timept time="0s" value="0s" interp="linear"/>
                <timept time="300s" value="600s" interp="linear"/>
              </timeMap>
              <adjust-volume amount="2dB"/>
            </asset-clip>
          </spine>
        </sequence>
      </project>
    </event>
  </library>
</fcpxml>"#;

#[test]
fn final_cut_places_connected_clips_through_their_parent() {
    let edit = parse(FINAL_CUT).unwrap();
    assert_eq!(edit.format, Format::Fcpxml);
    assert_eq!(edit.name, "Tutorial cut");
    let pictures: Vec<_> = edit
        .pieces
        .iter()
        .filter(|p| p.kind == Kind::Picture)
        .map(|p| {
            (
                p.track.as_str(),
                p.start_us,
                p.duration_us,
                p.from_us,
                p.speed,
            )
        })
        .collect();
    assert_eq!(
        pictures,
        vec![
            // The take's timecode starts at an hour, as the sequence's does.
            ("V1", 0, 8_000_000, 2_000_000, 1.0),
            ("V2", 3_000_000, 3_000_000, 0, 1.0),
            // Twice as fast: its start (3611 s in retimed time) is 7222 s of the file.
            ("V1", 8_000_000, 12_000_000, 3_622_000_000, 2.0),
        ]
    );
    let music = sound(&edit, "music");
    assert_eq!(music.len(), 1);
    // Connected to the first clip at its 3604 s, 2 s after its start (3602 s): 0:02.
    assert_eq!(music[0].start_us, 2_000_000);
    assert_eq!(music[0].from_us, 10_000_000);
    // Its own level: the voice clip it is connected to turns only itself up.
    assert_eq!(music[0].gain_db, Some(-16.0));
    assert_eq!(music[0].role, Some(Role::Music));
    let voice = sound(&edit, "dialogue");
    assert_eq!(voice.len(), 2);
    assert_eq!(voice[0].gain_db, Some(2.0));
    assert_eq!(edit.markers, vec![(4_000_000, "Intro".to_string())]);
    let m = measure(&edit);
    assert_eq!(m.overlays, 1);
    assert!((m.sped_share - 0.6).abs() < 0.01, "{}", m.sped_share);
}

#[test]
fn a_final_cut_level_reaches_inside_a_container_but_not_connected_clips() {
    let xml = r#"<fcpxml version="1.11">
  <resources>
    <format id="r1" frameDuration="1/25s"/>
    <asset id="r2" name="take" start="0s" duration="600s" hasVideo="1" hasAudio="1" src="file:///take.mov"/>
    <asset id="r3" name="song" start="0s" duration="200s" hasAudio="1" src="file:///song.m4a"/>
    <asset id="r5" name="hit" start="0s" duration="2s" hasAudio="1" src="file:///hit.wav"/>
  </resources>
  <library><event><project name="Levels"><sequence format="r1" duration="20s">
    <spine>
      <clip offset="0s" name="take" start="0s" duration="10s">
        <adjust-volume amount="-6dB"/>
        <video ref="r2" offset="0s" start="0s" duration="10s"/>
        <audio ref="r2" lane="-1" offset="0s" start="0s" duration="10s" role="dialogue">
          <adjust-volume amount="-2dB"/>
        </audio>
      </clip>
      <asset-clip ref="r2" offset="10s" name="take" start="10s" duration="10s" audioRole="dialogue">
        <adjust-volume amount="6dB"/>
        <asset-clip ref="r3" lane="-1" offset="12s" name="song" start="0s" duration="8s" audioRole="music">
          <adjust-volume amount="-20dB"/>
        </asset-clip>
        <asset-clip ref="r5" lane="-2" offset="14s" name="hit" start="0s" duration="1s" audioRole="effects"/>
      </asset-clip>
    </spine>
  </sequence></project></event></library>
</fcpxml>"#;
    let edit = parse(xml).unwrap();
    let levels = |track: &str| -> Vec<Option<f64>> {
        sound(&edit, track).iter().map(|p| p.gain_db).collect()
    };
    // The clip's -6 dB and its audio's own -2 dB add up: the audio is part of the clip.
    // The voice clip's +6 dB stays its own: the song and the hit connected to it keep theirs.
    assert_eq!(levels("dialogue"), [Some(-8.0), Some(6.0)]);
    assert_eq!(levels("music"), [Some(-20.0)]);
    assert_eq!(levels("effects"), [Some(0.0)]);
}

#[test]
fn an_fcpxmld_bundle_is_read_through_its_info_file() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("Cut.fcpxmld");
    std::fs::create_dir(&bundle).unwrap();
    std::fs::write(bundle.join("Info.fcpxml"), FINAL_CUT).unwrap();
    assert_eq!(read(&bundle).unwrap().pieces.len(), 6);
}

#[test]
fn a_file_that_is_no_timeline_says_what_to_export() {
    let err = parse("<html><body/></html>").unwrap_err();
    assert!(err.contains("Final Cut Pro XML"), "{err}");
    assert!(parse("{\"OTIO_SCHEMA\": \"Clip.2\"}").is_err());
}

fn handoff() -> Handoff {
    let take = Source {
        path: PathBuf::from("/p/media/take 1.mp4"),
        duration_us: 120_000_000,
        size: Some((1920, 1080)),
        rate: Some((30, 1)),
        sound: Some((48_000, 1)),
        still: false,
    };
    let song = Source {
        path: PathBuf::from("/p/music/song.mp3"),
        duration_us: 200_000_000,
        size: None,
        rate: None,
        sound: Some((44_100, 2)),
        still: false,
    };
    let piece = |source, start, frames, from_us, speed| HPiece {
        source,
        name: "take".into(),
        start,
        frames,
        from_us,
        speed,
        enabled: true,
    };
    let cut = vec![
        piece(0, 0, 90, 1_000_000, 1.0),
        piece(0, 90, 60, 5_200_000, 1.0),
        piece(0, 150, 90, 9_000_000, 2.0),
    ];
    let lane = |pieces| Lane {
        name: "x".into(),
        enabled: true,
        pieces,
    };
    Handoff {
        name: "Mine".into(),
        canvas: (1920, 1080),
        fps: 30,
        frames: 240,
        sources: vec![take, song],
        video: vec![lane(cut.clone())],
        audio: vec![lane(cut), lane(vec![piece(1, 0, 240, 0, 1.0)])],
        chapters: vec![(0, "Start".into()), (150, "Fast".into())],
        notes: vec![],
    }
}

/// Each piece as (kind, start, length, from, speed, file), to the nearest frame at 30 fps.
fn frames(edit: &Edit) -> Vec<(bool, u64, u64, u64, u64, String)> {
    let f = |us: u64| (us * 30 + 500_000) / 1_000_000;
    let mut all: Vec<_> = edit
        .pieces
        .iter()
        .map(|p| {
            (
                p.kind == Kind::Picture,
                f(p.start_us),
                f(p.duration_us),
                f(p.from_us),
                (p.speed * 100.0).round() as u64,
                p.file.as_deref().map(file_key).unwrap_or_default(),
            )
        })
        .collect();
    all.sort();
    all
}

#[test]
fn the_apps_own_hand_off_reads_back_as_it_was_cut() {
    let h = handoff();
    let mine = Edit::from_handoff(&h);
    for (text, format) in [(h.fcpxml(), Format::Fcpxml), (h.xmeml(), Format::Fcp7Xml)] {
        let back = parse(&text).unwrap();
        assert_eq!(back.format, format);
        assert_eq!(frames(&back), frames(&mine), "{format:?}");
        assert_eq!(back.markers.len(), 2, "{format:?}");
        // Nothing differs from the app's own cut.
        let lines = against(&back, &mine).join("\n");
        assert!(
            lines.contains("keeps 0:00.0 more in 0 stretches; the app keeps 0:00.0 more in 0"),
            "{lines}"
        );
    }
}
