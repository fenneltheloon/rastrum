use super::*;

/// The labels of the players, with what they double on.
fn labels(text: &str) -> String {
    let r = read(text);
    assert_eq!(r.trouble, None, "{text}");
    show(&r.players)
}

fn show(players: &[Player]) -> String {
    let all: Vec<String> = names(players).into_iter().zip(players).map(|(n, p)| if p.doubles.is_empty() { n.label } else { format!("{}({})", n.label, p.doubles.join(" ")) }).collect();
    all.join(" ")
}

const MOZART: &str = "oboe1 oboe2 bassoon1 bassoon2 horn1 horn2 horn3 horn4 violin1 violin2 viola cello double-bass";
const RAVEL: &str = "flute1 flute2 flute3(piccolo) oboe1 oboe2 oboe3(english-horn) clarinet1 clarinet2 clarinet3 bassoon1 bassoon2 bassoon3 horn1 horn2 horn3 horn4 trumpet1 trumpet2 trumpet3 trombone1 trombone2 trombone3 tuba timpani percussion1 percussion2 percussion3 percussion4 percussion5 harp1 harp2 celesta violin1 violin2 viola cello double-bass";

#[test]
fn publishers_write_it_differently() {
    // Mozart's Symphony No. 25 and Ravel's Pictures, as Wikipedia has them
    // from Chester Novello, Boosey & Hawkes and others.
    for t in ["0202 / 4000 / str", "0.2.0.2 - 4.0.0.0 - strings", "0 2 0 2 — 4 0 0 0 — str", "0202-4000-str", "0.2.0.2–4.0.0.0–str", "0202 4000 str", "0/2/0/2 - 4/0/0/0 - str", "2 ob, 2 bn, 4 hn, str", "2 oboes, 2 bassoons, 4 horns and strings"] {
        assert_eq!(labels(t), MOZART, "{t}");
    }
    for t in [
        "3(pic)3(ca)33 / 4331 / timp.5perc / 2 hp.cel / str",
        "3(III=picc).3(III=corA).3.3 - 4.3.3.1 - timp.perc(5) - cel - 2harps - strings",
        "3[1.2.3/pic] 3[1.2.3/Eh] 3 3 — 4 3 3 1 — tmp+5 — 2hp — cel — str",
        "3d1, 3d1, 3, 3 - 4, 3, 3, 1, timp, 5perc, 2hp, cel, str",
        "*3.*3.3.3 - 4.3.3.1 - timp.5perc - 2hp.cel - str",
    ] {
        assert_eq!(labels(t), RAVEL, "{t}");
    }
}

#[test]
fn doublings() {
    assert_eq!(labels("4(III,IV=picc)"), "flute1 flute2 flute3(piccolo) flute4(piccolo)");
    assert_eq!(labels("4(2pic)"), "flute1 flute2 flute3(piccolo) flute4(piccolo)");
    // The last player doubles first (Gould, p. 530).
    assert_eq!(labels("3(pic,afl)"), "flute1 flute2(alto-flute) flute3(piccolo)");
    assert_eq!(labels("3(II=afl, III=picc+afl)"), "flute1 flute2(alto-flute) flute3(piccolo alto-flute)");
    assert_eq!(labels("3[1/pic.2.Eh]"), "flute1(piccolo) flute2 english-horn");
    assert_eq!(labels("cl(Eb, bcl).vn(va)"), "clarinet(clarinet-eb bass-clarinet) violin(viola)");
    assert_eq!(labels("3.picc.afl.4.corA - 0.0.0.0"), "piccolo flute1 flute2 flute3 alto-flute oboe1 oboe2 oboe3 oboe4 english-horn");
    assert_eq!(labels("2+1.2.2.2 - 2.2.0.0 - T+2"), "piccolo flute1 flute2 oboe1 oboe2 clarinet1 clarinet2 bassoon1 bassoon2 horn1 horn2 trumpet1 trumpet2 timpani percussion1 percussion2");
}

#[test]
fn bands() {
    // Thompson Edition's code for wind bands.
    assert_eq!(
        labels("2+1, 2d1, 131111, 2+1, 211 - 5, 4, 3, 1, 1 - T+2, hp, pf, db"),
        "piccolo flute1 flute2 oboe1 oboe2(english-horn) clarinet-eb clarinet1 clarinet2 clarinet3 alto-clarinet bass-clarinet contra-alto-clarinet contrabass-clarinet \
         bassoon1 bassoon2 contrabassoon alto-sax1 alto-sax2 tenor-sax baritone-sax horn1 horn2 horn3 horn4 trumpet1 trumpet2 trumpet3 trumpet4 trumpet5 trombone1 trombone2 trombone3 \
         euphonium tuba double-bass harp piano timpani percussion1 percussion2"
    );
    let big = "alto-sax1 alto-sax2 tenor-sax1 tenor-sax2 baritone-sax trumpet1 trumpet2 trumpet3 trumpet4 trombone1 trombone2 trombone3 bass-trombone jazz-guitar piano double-bass drums";
    for t in ["5.4.4.4", "5/4/4/4", "5-4-4-4", "544", "5.4.4 + rhythm", "8&5", "big band", "Big band: 5.4.4.4", "5 sax.4 tpt.3 tbn.btbn.4 rhythm", "AATTB sax, 4 trumpets, 3 trombones, bass trombone, rhythm section"] {
        assert_eq!(labels(t), big, "{t}");
    }
    assert_eq!(labels("vox.2gtr.bass.drums"), "voice electric-guitar1 electric-guitar2 bass-guitar drums");
    assert_eq!(labels("vox/gtr/bass/drums"), "voice electric-guitar bass-guitar drums");
    assert_eq!(labels("voice-guitar-bass-drums"), "voice electric-guitar bass-guitar drums");
}

#[test]
fn choirs() {
    assert_eq!(labels("SATB"), "soprano alto tenor bass");
    assert_eq!(labels("SSATBarB"), "soprano1 soprano2 alto tenor baritone bass");
    assert_eq!(labels("SATB divisi"), labels("SSAATTBB"));
    assert_eq!(labels("SATB.SSA"), "choir1-soprano choir1-alto choir1-tenor choir1-bass choir2-soprano1 choir2-soprano2 choir2-alto");
    assert_eq!(labels("S.A.T.B"), "soprano alto tenor bass");
    // Soloists above the choir, both above the strings (Gould, p. 512).
    assert_eq!(labels("SATB soli.SATB chorus.str"), "solo-soprano solo-alto solo-tenor solo-bass soprano alto tenor bass violin1 violin2 viola cello double-bass");
    assert_eq!(labels("2.2.2.2 - 2.0.0.0 - str - solo vn").matches("horn2 solo-violin violin1").count(), 1);
    assert_eq!(labels("2tba.TBB"), "tuba1 tuba2 tenor bass1 bass2".replace("tuba1 tuba2 tenor bass1 bass2", "tenor bass1 bass2 tuba1 tuba2"));
}

#[test]
fn small_ensembles_stand_as_gould_has_them() {
    assert_eq!(labels("wind quintet"), "flute oboe clarinet horn bassoon");
    assert_eq!(labels("2ob.2cl.2bn.2hn"), "oboe1 oboe2 clarinet1 clarinet2 horn1 horn2 bassoon1 bassoon2");
    assert_eq!(labels("hn.2tpt.tbn.tba"), "trumpet1 trumpet2 horn trombone tuba");
    assert_eq!(labels("pf.vn.va.vc"), "violin viola cello piano");
    assert_eq!(labels("pf.voice.vc"), "voice cello piano");
    assert_eq!(labels("fl.vc.va.voice.pf"), "flute viola cello voice piano");
}

#[test]
fn reed_books() {
    let t = "WW1(fl,pic).WW2(fl).WW3(cl).WW4(ob,ca).WW5(cl,bcl).WW6(bn)/3hn.3tpt.3tbn.tuba/2perc/hp.2kbd/str(85443 players)";
    let r = read(t);
    assert_eq!(r.trouble, None);
    assert!(show(&r.players).starts_with("woodwind-1(piccolo) "), "{}", show(&r.players));
    let sizes: Vec<u16> = r.players.iter().filter_map(|p| p.count).collect();
    assert_eq!(sizes, [8, 5, 4, 4, 3]);
    let r = read("Reed 1: Flute/Piccolo/Clarinet/Alto Sax; Reed 2: Oboe, English Horn\nrhythm");
    assert_eq!(r.trouble, None);
    let reeds: Vec<_> = r.players.iter().filter_map(|p| Some((p.name.clone()?, p.instrument, p.doubles.len()))).collect();
    assert_eq!(reeds, [("Reed 1".into(), "flute", 3), ("Reed 2".into(), "oboe", 1)]);
}

#[test]
fn strings_by_size() {
    for t in ["str(8.6.4.4.2)", "strings 8.6.4.4.2", "2.2.2.2 - 2.2.0.0 - 8.6.4.4.2", "str 86442"] {
        let sizes: Vec<u16> = read(t).players.iter().filter_map(|p| p.count).collect();
        assert_eq!(sizes, [8, 6, 4, 4, 2], "{t}");
    }
    assert_eq!(labels("str(4.4.3.2.0)"), "violin1 violin2 viola cello");
}

#[test]
fn troubles_say_where() {
    for (text, at, has) in [
        ("2.2.2.2 - 2.2.0.0 - tmip - str", "tmip", "timp"),
        ("fl.blorp", "blorp", "blorp"),
        ("3(IV=picc)", "IV", "no player 4"),
        ("3(picc", "(", "not closed"),
        ("2.2.2.2 - 2.2.2.2.3 - str", "3", "too many"),
        ("99 fl", "99", "too many"),
        ("fl ? ob", "?", "no meaning"),
        ("timp - 7", "7", "not clear"),
    ] {
        let r = read(text);
        let t = r.trouble.unwrap_or_else(|| panic!("{text}: {}", show(&r.players)));
        assert_eq!(&text[t.at.clone()], at, "{text}: {}", t.message);
        assert!(t.message.contains(has), "{text}: {}", t.message);
    }
    assert!(read("").players.is_empty() && read("").trouble.is_none());
    // What Rastrum lacks is left out, and said.
    let r = read("4d2, 3+hph, 3, 3 - 8d4.3.3.1");
    assert_eq!((r.trouble, r.notes.len()), (None, 2), "{:?}", r.notes);
}

/// Nothing that is typed makes it fail.
#[test]
fn any_text_is_read() {
    let parts = ["3", "(", ")", "III", "=", "picc", ".", "-", "/", "+", "2", "str", "SATB", "Reed", ":", "d", "solo", "*", "&", "[", "perc", "vn", "12", "4331", " ", "div", "T", "5", "sax", "♭", "é"];
    let mut x = 7u32;
    for _ in 0..10_000 {
        let mut s = String::new();
        for _ in 0..x % 9 + 1 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            s.push_str(parts[(x >> 16) as usize % parts.len()]);
        }
        let r = read(&s);
        names(&r.players);
        write(&r.players);
        if let Some(t) = r.trouble {
            assert!(s.get(t.at).is_some(), "{s}");
        }
    }
}

#[test]
fn presets_are_read_and_written() {
    for p in PRESETS {
        let r = read(p.shorthand);
        assert_eq!(r.trouble, None, "{}", p.title);
        let text = write(&r.players);
        let again = read(&text);
        assert_eq!(again.trouble, None, "{text}");
        assert_eq!(show(&again.players), show(&r.players), "{}: {text}", p.title);
        assert_eq!(again.players, r.players, "{}: {text}", p.title);
    }
    assert_eq!(write(&read("3(pic)3(ca)33 / 4331 / timp.5perc / 2 hp.cel / str").players), "3(III=picc).3(III=corA).3.3 - 4.3.3.1 - timp.perc(5) - 2hp.cel - strings");
}

/// Every instrument can be added to any preset by hand, and the shorthand
/// still says the same.
#[test]
fn what_is_built_by_hand_is_written() {
    for p in PRESETS {
        for i in rastrum_core::instruments::INSTRUMENTS.iter().filter(|i| !i.is_sketch()) {
            let mut players = read(p.shorthand).players;
            let at = add(&mut players, Player { doubles: vec!["piccolo"], ..Player::new(i.id) });
            assert_eq!(players[at].instrument, i.id);
            players[at].doubles.retain(|d| *d != i.id);
            let text = write(&players);
            let again = read(&text);
            assert_eq!(again.trouble, None, "{text}");
            let (mut a, mut b): (Vec<_>, Vec<_>) = (players.iter().map(|p| (p.instrument, p.doubles.clone())).collect(), again.players.iter().map(|p| (p.instrument, p.doubles.clone())).collect());
            a.sort();
            b.sort();
            assert_eq!(a, b, "{} + {}: {text}", p.title, i.id);
        }
    }
}
