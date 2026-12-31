//! Writes the shorthand of an ensemble, so that [`read`](super::read) gives
//! the same ensemble back. Names given by hand, other than those of reed
//! books, and an order of the players of their own are not in it.

use rastrum_core::instruments::Family;

use super::names::short;
use super::{kind, Kind, Player};

/// Numbers for these, in this order.
const WINDS: [&str; 4] = ["flute", "oboe", "clarinet", "bassoon"];
const BRASS: [&str; 4] = ["horn", "trumpet", "trombone", "tuba"];

/// `picc`, `2hp`, `fl(picc)`, `3cl(II=clA,III=bcl)`.
fn named(id: &'static str, players: &[&Player]) -> String {
    let n = players.len();
    format!("{}{}{}", if n > 1 { n.to_string() } else { String::new() }, short(id), doubles(players))
}

fn doubles(players: &[&Player]) -> String {
    let list = |p: &Player| p.doubles.iter().map(|d| short(d)).collect::<Vec<_>>().join("+");
    let all: Vec<String> = players
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.doubles.is_empty())
        .map(|(i, p)| if players.len() == 1 { list(p) } else { format!("{}={}", rastrum_core::work::roman(i + 1), list(p)) })
        .collect();
    if all.is_empty() { String::new() } else { format!("({})", all.join(",")) }
}

/// `perc(3)`. A bare list after it would be what the players hit.
fn percussion(players: &[&Player]) -> String {
    let n = players.len();
    let all = doubles(players);
    let all = if n == 1 && !all.is_empty() { all.replacen('(', "(I=", 1) } else { all };
    if n > 1 { format!("perc({n}){all}") } else { format!("perc{all}") }
}

/// The names of `players`, those of one instrument together.
fn names(players: &[&Player]) -> Vec<String> {
    let mut out: Vec<(&'static str, Vec<&Player>)> = vec![];
    for p in players {
        match out.iter_mut().find(|o| o.0 == p.instrument) {
            Some(o) => o.1.push(p),
            None => out.push((p.instrument, vec![p])),
        }
    }
    out.into_iter().map(|(id, p)| if id == "percussion" { percussion(&p) } else { named(id, &p) }).collect()
}

/// The shorthand of an ensemble.
pub fn write(players: &[Player]) -> String {
    let k = kind(players);
    let is = |p: &Player| p.name.as_deref().is_some_and(|n| n.starts_with("Reed ") || n.starts_with("Woodwind "));
    let books: Vec<&Player> = players.iter().filter(|p| is(p)).collect();
    let solo: Vec<&Player> = players.iter().filter(|p| !is(p) && p.solo).collect();
    let plain: Vec<&Player> = players.iter().filter(|p| !is(p) && !p.solo).collect();
    let of = |f: &[Family]| -> Vec<&Player> { plain.iter().copied().filter(|p| f.contains(&p.instrument().family)).collect() };
    let (winds, saxes, brass) = (of(&[Family::Woodwind]), of(&[Family::Saxophone]), of(&[Family::Brass]));
    let strings = of(&[Family::Strings]);
    let count = |id: &str| plain.iter().filter(|p| p.instrument == id).count();
    let full = [("violin", 2), ("viola", 1), ("cello", 1), ("double-bass", 1)].iter().all(|(id, n)| count(id) == *n) && strings.len() == 5 && strings.iter().all(|p| p.doubles.is_empty());

    let mut out: Vec<String> = vec![];
    for b in books {
        let all: Vec<&str> = std::iter::once(b.instrument).chain(b.doubles.iter().copied()).map(short).collect();
        out.push(format!("{} ({})", b.name.as_deref().unwrap_or_default(), all.join(", ")));
    }
    let mut out = if out.is_empty() { vec![] } else { vec![out.join(".")] };
    // Numbers say more than names once there are strings, or both families.
    let numbers = |ids: &[&'static str; 4], all: &[&Player]| -> String {
        let mut s: Vec<String> = ids
            .iter()
            .map(|id| {
                let p: Vec<&Player> = all.iter().copied().filter(|p| p.instrument == *id).collect();
                format!("{}{}", p.len(), if p.len() == 1 && !p[0].doubles.is_empty() { format!("(I={})", doubles(&p).trim_matches(|c| c == '(' || c == ')')) } else { doubles(&p) })
            })
            .collect();
        let others: Vec<&Player> = all.iter().copied().filter(|p| !ids.contains(&p.instrument)).collect();
        s.extend(names(&others));
        s.join(".")
    };
    let has = |ids: &[&str; 4], all: &[&Player]| all.iter().any(|p| ids.contains(&p.instrument));
    if k == Kind::Orchestra && has(&WINDS, &winds) && (full || has(&BRASS, &brass)) {
        out.push(numbers(&WINDS, &winds) + &names(&saxes).iter().map(|s| format!(".{s}")).collect::<String>());
        out.push(numbers(&BRASS, &brass));
    } else {
        // Of a small group in one list, as they stand in the score.
        if k == Kind::Small {
            out.extend(small(&plain, full));
            return finish(out, &solo);
        }
        out.extend([&winds, &saxes, &brass].into_iter().filter(|f| !f.is_empty()).map(|f| names(f).join(".")));
    }
    let percussion = of(&[Family::Percussion]);
    let others = of(&[Family::PluckedStrings, Family::Keyboard, Family::Rhythm, Family::World]);
    out.extend([percussion, others].iter().filter(|f| !f.is_empty()).map(|f| names(f).join(".")));
    let voices = of(&[Family::Voice]);
    if !voices.is_empty() {
        out.push(sung(&voices));
    }
    if full {
        out.push(section(&strings));
    } else if !strings.is_empty() {
        out.push(names(&strings).join("."));
    }
    finish(out, &solo)
}

fn section(strings: &[&Player]) -> String {
    let sizes: Vec<String> = strings.iter().filter_map(|p| p.count).map(|c| c.to_string()).collect();
    if sizes.len() == 5 { format!("strings({})", sizes.join(".")) } else { "strings".into() }
}

fn small(players: &[&Player], full: bool) -> Vec<String> {
    let voices: Vec<&Player> = players.iter().copied().filter(|p| p.instrument().family == Family::Voice).collect();
    let mut out = vec![];
    if !voices.is_empty() {
        out.push(sung(&voices));
    }
    let strings: Vec<&Player> = players.iter().copied().filter(|p| p.instrument().family == Family::Strings).collect();
    let rest: Vec<&Player> = players.iter().copied().filter(|p| p.instrument().family != Family::Voice && !(full && p.instrument().family == Family::Strings)).collect();
    if full {
        out.push(section(&strings));
    }
    out.extend(names(&rest));
    vec![out.join(".")]
}

/// `SSATB`, `SATB.SATB`, or by name where a voice has no letter.
fn sung(voices: &[&Player]) -> String {
    let letter = |id: &str| match id {
        "soprano" => "S",
        "mezzo-soprano" => "Mez",
        "alto" => "A",
        "countertenor" => "Ct",
        "tenor" => "T",
        "baritone" => "Bar",
        "bass" => "B",
        _ => "",
    };
    let mut choirs: Vec<u8> = voices.iter().map(|v| v.choir).collect();
    choirs.sort();
    choirs.dedup();
    let one = |c: u8| -> String {
        let all: Vec<&Player> = voices.iter().copied().filter(|v| v.choir == c).collect();
        let mut sorted = all.clone();
        let rank = |id: &str| ["soprano", "mezzo-soprano", "alto", "countertenor", "tenor", "baritone", "bass"].iter().position(|o| *o == id);
        sorted.sort_by_key(|p| rank(p.instrument));
        if all.iter().any(|v| letter(v.instrument).is_empty() || !v.doubles.is_empty()) || all.len() == 1 {
            return names(&all).join(".");
        }
        sorted.iter().map(|v| letter(v.instrument)).collect()
    };
    choirs.into_iter().map(one).collect::<Vec<_>>().join(".")
}

fn finish(mut out: Vec<String>, solo: &[&Player]) -> String {
    if !solo.is_empty() {
        out.push(names(solo).iter().map(|n| format!("solo {n}")).collect::<Vec<_>>().join("."));
    }
    out.retain(|s| !s.is_empty());
    let all = out.join(" - ");
    // Beside drums a plain guitar is read as an electric one.
    if all.contains("drums") { all } else { all.replace("acoustic guitar", "gtr") }
}
