use ninjask::battle::Team;
use ninjask::dex::team::parse_packed;
use ninjask::Dex;
use spc_host::sanitize::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn main() {
    let dex = Arc::new(Dex::from_json(&std::fs::read_to_string("../data/derived/format/gen9championsvgc2026regmc.json").unwrap()).unwrap());
    let teams: Vec<Team> = std::fs::read_to_string("../pools/vgcpastes-regmc.txt").unwrap().lines().filter(|l| !l.trim().is_empty())
        .map(|l| Team::new(&dex, &parse_packed(&dex, l).unwrap())).collect();
    let pl = pools(&dex);
    println!("pools: abilities {} items {} moves {}", pl.abilities.len(), pl.items.len(), pl.moves.len());
    let n: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(300);
    let mut sites: BTreeMap<String, usize> = BTreeMap::new();
    let mut lines: BTreeMap<String, usize> = BTreeMap::new();
    let (mut ok, mut skipped) = (0, 0);
    let verbose = std::env::args().nth(2).is_some();
    for id in 0..n {
        let Some(mut bt) = build(&dex, &teams, &pl, id, (id % 3) as usize) else { skipped += 1; continue };
        let mut x = Xs(id * 77 + 5);
        bt.rng.trace = Some(vec![]);
        bt.log_enabled = true;
        let n0 = bt.log.len();
        choose(&mut bt, &mut x);
        ok += 1;
        for t in bt.rng.trace.as_ref().unwrap() {
            if let Some(rest) = t.strip_prefix("# sort ") {
                let k = rest.split(" of ").next().unwrap().to_string();
                let k = k.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
                let k = k.rsplit("ninjask-spc/").next().unwrap().to_string();
                *sites.entry(k).or_default() += 1;
            }
        }
        let ll = bt.log_lines(ninjask::battle::log::Viewer::Omniscient, n0);
        if std::env::var("SHOWSW").is_ok() && ll.iter().any(|l| l.starts_with("|switch|")||l.starts_with("|-ability|")||l.starts_with("|-unboost")||l.starts_with("|-fieldstart")) { println!("--- id {id} req {:?}", bt.request); for l in &ll { println!("{l}"); } }
        for l in ll {
            let kind: String = l.split('|').nth(1).unwrap_or("").to_string();
            *lines.entry(kind).or_default() += 1;
            if verbose && id < 3 { println!("{l}"); }
        }
    }
    println!("ok {ok} skipped {skipped}");
    for (k, v) in &sites { println!("sort {v:6} {k}"); }
    for (k, v) in &lines { println!("line {v:6} {k}"); }
}
