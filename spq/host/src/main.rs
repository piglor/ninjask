//! SP-Q host (M0): packs declared `damage` queries, runs the fork's pure device path on the GPU (`spq-kernel`, PTX for sm_120)
//! and compares every answer with (1) the CPU twin of the same source and (2) the CPU declared layer (`ninjask::declared`),
//! byte for byte on the serialised outcome. Also measures throughput and the abstention share.
//!
//!   spq-host PTX DEX.json BLOCKERS.json CASES.jsonl N_QUERIES SEED [--sort] TEAMS.jsonl...
use cudarc::driver::*;
use cudarc::nvrtc::Ptx;
use ninjask::declared::device::{unpack, Admission, Tables};
use ninjask::declared::device_core::*;
use ninjask::declared::{
    Combatant, FieldState, KoBlockers, Outcome, Prober, Query, SetSpec, SideState, Stages,
};
use ninjask::Dex;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

/// A Showdown paste (the generator's export) to sets.
fn parse_paste(paste: &str) -> Vec<SetSpec> {
    let mut out = Vec::new();
    for block in paste.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        if lines.is_empty() {
            continue;
        }
        let (head, item) = match lines[0].split_once(" @ ") {
            Some((h, i)) => (h.trim(), i.trim()),
            None => (lines[0], ""),
        };
        let mut species = head.to_string();
        let mut gender = String::new();
        for g in [" (M)", " (F)"] {
            if let Some(s) = species.strip_suffix(g) {
                gender = g.trim().trim_matches(|c| c == '(' || c == ')').to_string();
                species = s.to_string();
            }
        }
        if let (Some(a), Some(b)) = (species.rfind('('), species.rfind(')')) {
            species = species[a + 1..b].to_string();
        }
        let (mut ability, mut nature, mut level, mut points, mut moves) =
            (String::new(), String::new(), None, [0u16; 6], Vec::new());
        for l in &lines[1..] {
            if let Some(v) = l.strip_prefix("Ability: ") {
                ability = v.to_string();
            } else if let Some(v) = l.strip_prefix("Level: ") {
                level = v.parse().ok();
            } else if let Some(v) = l.strip_prefix("EVs: ") {
                for part in v.split('/') {
                    let mut it = part.trim().split_whitespace();
                    let n: u16 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                    let k = match it.next().unwrap_or("") {
                        "HP" => 0,
                        "Atk" => 1,
                        "Def" => 2,
                        "SpA" => 3,
                        "SpD" => 4,
                        _ => 5,
                    };
                    points[k] = n;
                }
            } else if let Some(v) = l.strip_suffix(" Nature") {
                nature = v.to_string();
            } else if let Some(v) = l.strip_prefix("- ") {
                moves.push(v.to_string());
            }
        }
        out.push(SetSpec { species, item: item.to_string(), ability, moves, nature, gender, points, level });
    }
    out
}

fn stages(r: &mut Rng) -> Stages {
    let mut s = [0i8; 5];
    for v in s.iter_mut() {
        if r.chance(15) {
            *v = (r.below(9) as i8) - 4;
        }
    }
    Stages { atk: s[0], def: s[1], spa: s[2], spd: s[3], spe: s[4] }
}

fn field(r: &mut Rng) -> FieldState {
    let pick = |r: &mut Rng, pct: u64, v: &[&str]| -> Option<String> {
        r.chance(pct).then(|| v[r.below(v.len() as u64) as usize].to_string())
    };
    let side = |r: &mut Rng| SideState {
        aurora_veil: r.chance(2),
        light_screen: r.chance(4),
        reflect: r.chance(4),
        tailwind: r.chance(10),
    };
    FieldState {
        weather: pick(r, 30, &["raindance", "sunnyday", "sandstorm", "snowscape"]),
        terrain: pick(r, 12, &["grassyterrain", "psychicterrain", "electricterrain", "mistyterrain"]),
        trick_room: r.chance(8),
        sides: [side(r), side(r)],
    }
}

fn status(r: &mut Rng) -> Option<String> {
    r.chance(12).then(|| ["brn", "par", "psn", "tox", "slp", "frz"][r.below(6) as usize].to_string())
}

fn med(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Register every set of every team of the files; returns the team lists of set ids.
fn register_teams(p: &mut Prober, files: &str, next_id: &mut u32) -> Vec<Vec<u32>> {
    let mut team_sets = Vec::new();
    for f in files.split(',').filter(|f| !f.is_empty()) {
        for line in std::fs::read_to_string(f).unwrap().lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            let Some(paste) = v["paste"].as_str() else { continue };
            let mut ids = Vec::new();
            for s in parse_paste(paste) {
                if p.register_set(*next_id, &s).is_ok() {
                    ids.push(*next_id);
                }
                *next_id += 1;
            }
            if ids.len() >= 2 {
                team_sets.push(ids);
            }
        }
    }
    team_sets
}

/// Random damage queries over the registered teams, with a builder-like declared state.
fn gen_queries(p: &Prober, tables: &Tables, team_sets: &[Vec<u32>], n: usize, seed: u64) -> Vec<Query> {
    let mut rng = Rng(seed | 1);
    let mut out: Vec<Query> = Vec::with_capacity(n);
    let mut guard = 0;
    while out.len() < n && guard < n * 20 {
        guard += 1;
        let ta = &team_sets[rng.below(team_sets.len() as u64) as usize];
        let tb = &team_sets[rng.below(team_sets.len() as u64) as usize];
        let (sa, sd) = (ta[rng.below(ta.len() as u64) as usize], tb[rng.below(tb.len() as u64) as usize]);
        let Some(ids) = p.set_move_ids(sa) else { continue };
        let dmg: Vec<&String> = ids.iter().filter(|id| p.is_damaging(id)).collect();
        if dmg.is_empty() {
            continue;
        }
        let mv = dmg[rng.below(dmg.len() as u64) as usize].clone();
        let hp = |r: &mut Rng, max: u32| (r.chance(50) && max > 1).then(|| 1 + r.below(max as u64) as u32);
        let mega = |r: &mut Rng| r.chance(3);
        out.push(Query::Damage {
            attacker: Combatant { set: sa, boosts: stages(&mut rng), status: status(&mut rng), hp: hp(&mut rng, tables.sets[sa as usize][S_STATS]), mega: mega(&mut rng) },
            defender: Combatant { set: sd, boosts: stages(&mut rng), status: status(&mut rng), hp: hp(&mut rng, tables.sets[sd as usize][S_STATS]), mega: mega(&mut rng) },
            move_id: mv,
            state: field(&mut rng),
        });
    }
    out
}

/// The entity sweep of the admission run: for every candidate ability and item, a few registered holders each meet every pure
/// damaging move of the dex, as attacker and as defender, in a random state richer than the play distribution (so a move-type
/// trigger such as Liquid Voice's sound moves, or a status trigger such as Merciless, is exercised, not left to chance).
fn gen_sweep(p: &mut Prober, next_id: &mut u32, team_sets: &[Vec<u32>], seed: u64, holders: usize) -> Vec<Query> {
    let mut rng = Rng(seed | 1);
    let all: Vec<u32> = team_sets.iter().flatten().copied().collect();
    let mut by_entity: BTreeMap<(char, String), Vec<u32>> = BTreeMap::new();
    for &sid in &all {
        if let Some((a, i)) = p.set_entities(sid) {
            by_entity.entry(('a', a)).or_default().push(sid);
            if let Some(i) = i {
                by_entity.entry(('i', i)).or_default().push(sid);
            }
        }
    }
    let tables = p.device_tables();
    let moves: Vec<String> = (0..tables.moves.len())
        .filter(|&m| tables.moves[m][M_FLAGS] & MF_OK != 0)
        .map(|m| p.move_name(m as u32))
        .collect();
    let sizes: Vec<u32> = tables.sets.iter().map(|r| r[S_STATS]).collect();
    let rich = |r: &mut Rng, set: u32| -> Combatant {
        let mut s = [0i8; 5];
        for v in s.iter_mut() {
            if r.chance(30) {
                *v = (r.below(13) as i8) - 6;
            }
        }
        let max = sizes.get(set as usize).copied().unwrap_or(1).max(1);
        Combatant {
            set,
            boosts: Stages { atk: s[0], def: s[1], spa: s[2], spd: s[3], spe: s[4] },
            status: r.chance(35).then(|| ["brn", "par", "psn", "tox", "slp", "frz"][r.below(6) as usize].to_string()),
            hp: (r.chance(50) && max > 1).then(|| 1 + r.below(max as u64) as u32),
            mega: false,
        }
    };
    let rich_field = |r: &mut Rng| -> FieldState {
        let pick = |r: &mut Rng, pct: u64, v: &[&str]| -> Option<String> { r.chance(pct).then(|| v[r.below(v.len() as u64) as usize].to_string()) };
        let side = |r: &mut Rng| SideState { aurora_veil: r.chance(5), light_screen: r.chance(10), reflect: r.chance(10), tailwind: r.chance(10) };
        FieldState { weather: pick(r, 50, &["raindance", "sunnyday", "sandstorm", "snowscape"]), terrain: pick(r, 8, &["grassyterrain", "psychicterrain", "electricterrain", "mistyterrain"]), trick_room: r.chance(8), sides: [side(r), side(r)] }
    };
    let mut out = Vec::new();
    for (_, sets) in by_entity {
        for k in 0..holders.min(sets.len()) {
            let first = sets[(rng.below(sets.len() as u64) as usize + k) % sets.len()];
            // The holder as drawn, and the same set with no item.
            let clone = *next_id;
            *next_id += 1;
            let mut variants = vec![first];
            if p.register_itemless_clone(first, clone) {
                variants.push(clone);
            }
            for holder in variants {
            for mv in &moves {
                let other = all[rng.below(all.len() as u64) as usize];
                out.push(Query::Damage { attacker: rich(&mut rng, holder), defender: rich(&mut rng, other), move_id: mv.clone(), state: rich_field(&mut rng) });
                let other = all[rng.below(all.len() as u64) as usize];
                out.push(Query::Damage { attacker: rich(&mut rng, other), defender: rich(&mut rng, holder), move_id: mv.clone(), state: rich_field(&mut rng) });
            }
            }
        }
    }
    out
}

/// The entities of a query's two sets: attacker ability, attacker item, defender ability, defender item.
fn entities(p: &Prober, q: &Query) -> Vec<(char, String)> {
    let Query::Damage { attacker, defender, .. } = q else { return vec![] };
    let mut v = Vec::new();
    for s in [attacker.set, defender.set] {
        if let Some((a, i)) = p.set_entities(s) {
            v.push(('a', a));
            if let Some(i) = i {
                v.push(('i', i));
            }
        }
    }
    v
}

/// The admission run: the pure path against the CPU layer over `qs`; greedy removal of the entities the differences implicate
/// (the one in most remaining differences first), then a confirming pass that counts the exercising queries and admits only
/// entities with at least `k_min`. Returns the admission, with a report on stderr.
fn admit(p: &mut Prober, qs: &[Query], k_min: usize) -> Admission {
    let mut cur = p.device_candidates();
    println!("admission: {} candidate abilities, {} candidate items (event-clean in the dex tables)", cur.abilities.len(), cur.items.len());
    p.set_device_admission(Some(cur.clone()));
    let tables = p.device_tables();
    // Pass 1: the differences under the candidate admission.
    let mut diffs: Vec<Vec<(char, String)>> = Vec::new();
    for q in qs {
        let rec = p.pack_query(q).unwrap();
        let mut o = [0u32; OUT_WORDS];
        answer(&tables.view(), &rec, &mut o);
        let Some(got) = unpack(&o) else { continue };
        let want = p.answer(q);
        if serde_json::to_vec(&got).unwrap() != serde_json::to_vec(&want).unwrap() {
            diffs.push(entities(p, q));
        }
    }
    println!("admission pass 1: {} queries, {} differences under the candidate admission", qs.len(), diffs.len());
    // Greedy hitting set.
    let mut rejected: Vec<(char, String)> = Vec::new();
    loop {
        let mut count: BTreeMap<(char, String), usize> = BTreeMap::new();
        for d in &diffs {
            for e in d {
                *count.entry(e.clone()).or_insert(0) += 1;
            }
        }
        let Some((e, c)) = count.into_iter().max_by_key(|(e, c)| (*c, std::cmp::Reverse(e.clone()))) else { break };
        rejected.push(e.clone());
        let _ = c;
        diffs.retain(|d| !d.contains(&e));
    }
    for (k, id) in &rejected {
        if *k == 'a' { cur.abilities.remove(id); } else { cur.items.remove(id); }
    }
    println!("admission: rejected {} entities by differences: {:?}", rejected.len(), rejected);
    // Pass 2: confirm, count exercising queries.
    p.set_device_admission(Some(cur.clone()));
    let tables = p.device_tables();
    let mut ex: BTreeMap<(char, String), usize> = BTreeMap::new();
    let mut diff2 = 0;
    for q in qs {
        let rec = p.pack_query(q).unwrap();
        let mut o = [0u32; OUT_WORDS];
        answer(&tables.view(), &rec, &mut o);
        let Some(got) = unpack(&o) else { continue };
        let want = p.answer(q);
        if serde_json::to_vec(&got).unwrap() != serde_json::to_vec(&want).unwrap() {
            diff2 += 1;
        }
        let mut seen = std::collections::HashSet::new();
        for e in entities(p, q) {
            if seen.insert(e.clone()) {
                *ex.entry(e).or_insert(0) += 1;
            }
        }
    }
    println!("admission pass 2: {diff2} differences under the reduced admission");
    let mut low = 0;
    let mut out = Admission::default();
    for id in &cur.abilities {
        if ex.get(&('a', id.clone())).copied().unwrap_or(0) >= k_min { out.abilities.insert(id.clone()); } else { low += 1; }
    }
    for id in &cur.items {
        if ex.get(&('i', id.clone())).copied().unwrap_or(0) >= k_min { out.items.insert(id.clone()); } else { low += 1; }
    }
    println!("admission: {} abilities, {} items admitted (floor {k_min} exercising queries; {low} below the floor)", out.abilities.len(), out.items.len());
    let mut ab: Vec<_> = out.abilities.iter().cloned().collect(); ab.sort();
    let mut it: Vec<_> = out.items.iter().cloned().collect(); it.sort();
    println!("admitted abilities: {}", ab.join(","));
    println!("admitted items: {}", it.join(","));
    if let Ok(path) = std::env::var("SPQ_ADMISSION_OUT") {
        let j = serde_json::json!({"abilities": ab, "items": it});
        std::fs::write(path, serde_json::to_string_pretty(&j).unwrap() + "\n").unwrap();
    }
    out
}

fn main() {
    let mut a: Vec<String> = std::env::args().collect();
    let sort = if let Some(i) = a.iter().position(|x| x == "--sort") { a.remove(i); true } else { false };
    let ptx = std::fs::read_to_string(&a[1]).unwrap();
    let dex_json = std::fs::read_to_string(&a[2]).unwrap();
    let blockers: Value = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let cases_path = &a[4];
    let n_queries: usize = a[5].parse().unwrap();
    let seed: u64 = a[6].parse().unwrap();
    let n_admit: usize = a[7].parse().unwrap();
    let admit_files = &a[8];
    let eval_files = &a[9];

    let dex = Arc::new(Dex::from_json(&dex_json).unwrap());
    let mut p = Prober::new(dex.clone());
    let list = |k: &str| -> HashSet<String> {
        blockers[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
    };
    p.set_ko_blockers(KoBlockers { items: list("items"), abilities: list("abilities") });

    let mut next_id: u32 = 0;
    let admit_teams = register_teams(&mut p, admit_files, &mut next_id);
    let eval_teams = register_teams(&mut p, eval_files, &mut next_id);
    println!("admission teams {}, evaluation teams {}, sets up to id {}", admit_teams.len(), eval_teams.len(), next_id);

    let mut case_queries: Vec<Query> = Vec::new();
    for line in std::fs::read_to_string(cases_path).unwrap().lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let sets: Vec<SetSpec> = serde_json::from_value(v["sets"].clone()).unwrap();
        let mut q: Query = serde_json::from_value(v["query"].clone()).unwrap();
        let Query::Damage { attacker, defender, .. } = &mut q else { continue };
        let base = next_id;
        let mut ok = true;
        for (i, s) in sets.iter().enumerate() {
            ok &= p.register_set(base + i as u32, s).is_ok();
        }
        next_id += sets.len() as u32;
        attacker.set += base;
        defender.set += base;
        if ok {
            case_queries.push(q);
        }
    }
    println!("committed damage cases {}", case_queries.len());

    // Admission corpus (its own seed, its own teams), then the admitted tables.
    p.set_device_admission(Some(p.device_candidates()));
    let cand_tables = p.device_tables();
    let admit_qs = gen_queries(&p, &cand_tables, &admit_teams, n_admit, seed ^ 0x5eed_a001);
    let mut admit_qs = admit_qs;
    let sweep = gen_sweep(&mut p, &mut next_id, &admit_teams, seed ^ 0x5eed_b002, 6);
    println!("admission corpus: {} random + {} entity-sweep queries", admit_qs.len(), sweep.len());
    admit_qs.extend(sweep);
    let adm = admit(&mut p, &admit_qs, 100);
    drop(admit_qs);
    p.set_device_admission(Some(adm));
    let tables: Tables = p.device_tables();
    let pure_sets = tables.sets.iter().filter(|s| s[S_FLAGS] & SF_OK != 0).count();
    let reg_sets = tables.sets.iter().filter(|s| s[S_STATS] != 0).count();
    let pure_moves = tables.moves.iter().filter(|m| m[M_FLAGS] & MF_OK != 0).count();
    let unsup_moves = tables.moves.iter().filter(|m| m[M_FLAGS] & MF_UNSUPPORTED != 0).count();
    println!(
        "device tables: {} set rows ({} registered, {} pure), {} moves ({} pure, {} unsupported-kind), chart {} bytes",
        tables.sets.len(), reg_sets, pure_sets, tables.moves.len(), pure_moves, unsup_moves, tables.chart.len()
    );
    {
        // Why a set is not pure: the dex's event tables, the item, the admission.
        let mut why: BTreeMap<String, usize> = BTreeMap::new();
        for sid in 0..next_id {
            if p.set_entities(sid).is_none() { continue; }
            let w = p.set_why(sid);
            *why.entry(w.split(':').next().unwrap().to_string() + if w == "pure" { "" } else { ":" }).or_insert(0) += 1;
        }
        println!("set purity (all {} registered): {:?}", next_id, why);
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for sid in 0..next_id { if p.set_entities(sid).is_some() { let w = p.set_why(sid); if w != "pure" { *by.entry(w).or_insert(0) += 1; } } }
        let mut top: Vec<_> = by.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1));
        println!("top non-pure set causes: {:?}", &top[..top.len().min(45)]);
        let cand = p.device_candidates();
        let mut dirty_a: Vec<String> = Vec::new();
        for i in 0..p.n_abilities() { let id = p.ability_name(i); if !cand.abilities.contains(&id) { dirty_a.push(id); } }
        println!("event-dirty abilities ({}): {}", dirty_a.len(), dirty_a.join(","));
    }
    let fresh = gen_queries(&p, &tables, &eval_teams, n_queries, seed);
    println!("fresh evaluation queries {} (teams disjoint from the admission corpus)", fresh.len());

    // CUDA.
    let ctx = CudaContext::new(0).unwrap();
    println!("device: {} cc={:?}", ctx.name().unwrap(), ctx.compute_capability().unwrap());
    let stream = ctx.default_stream();
    let t = Instant::now();
    let m = ctx.load_module(Ptx::from_src(ptx)).unwrap();
    let f = m.load_function("damage_k").unwrap();
    println!("PTX JIT-load for sm_120: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let d_header = stream.clone_htod(&tables.header).unwrap();
    let d_sets = stream.clone_htod(&tables.sets.iter().flatten().copied().collect::<Vec<u32>>()).unwrap();
    let d_moves = stream.clone_htod(&tables.moves.iter().flatten().copied().collect::<Vec<u32>>()).unwrap();
    let d_chart = stream.clone_htod(&tables.chart).unwrap();
    let (n_sets, n_moves, chart_len) = (tables.sets.len() as u32, tables.moves.len() as u32, tables.chart.len() as u32);

    let run_gpu = |recs: &[[u32; Q_WORDS]]| -> Vec<u32> {
        let n = recs.len() as u32;
        let flat: Vec<u32> = recs.iter().flatten().copied().collect();
        let d_in = stream.clone_htod(&flat).unwrap();
        let mut d_out = stream.alloc_zeros::<u32>(recs.len() * OUT_WORDS).unwrap();
        let cfg = LaunchConfig { grid_dim: ((n + 127) / 128, 1, 1), block_dim: (128, 1, 1), shared_mem_bytes: 0 };
        let mut lb = stream.launch_builder(&f);
        lb.arg(&d_header).arg(&d_sets).arg(&n_sets).arg(&d_moves).arg(&n_moves).arg(&d_chart).arg(&chart_len).arg(&d_in).arg(&mut d_out).arg(&n);
        unsafe { lb.launch(cfg).unwrap(); }
        stream.clone_dtoh(&d_out).unwrap()
    };

    // Differential: GPU vs twin (words) and vs CPU layer (bytes), per corpus.
    let mut grand = (0usize, 0usize, 0usize, 0usize);
    for (name, qs) in [("committed-cases", &case_queries), ("fresh", &fresh)] {
        let recs: Vec<[u32; Q_WORDS]> = qs.iter().map(|q| p.pack_query(q).expect("an encodable query")).collect();
        let gpu = run_gpu(&recs);
        let (mut answered, mut diffs_twin, mut diffs_cpu, mut abstain) = (0usize, 0usize, 0usize, 0usize);
        let mut codes: BTreeMap<u32, usize> = BTreeMap::new();
        let mut cpu_kinds: BTreeMap<&str, usize> = BTreeMap::new();
        let mut abstain_entity: BTreeMap<String, usize> = BTreeMap::new();
        for (i, q) in qs.iter().enumerate() {
            let mut twin = [0u32; OUT_WORDS];
            answer(&tables.view(), &recs[i], &mut twin);
            let g = &gpu[i * OUT_WORDS..(i + 1) * OUT_WORDS];
            if g != &twin[..] {
                diffs_twin += 1;
            }
            *codes.entry(twin[O_CODE]).or_insert(0) += 1;
            let mut gw = [0u32; OUT_WORDS];
            gw.copy_from_slice(g);
            match unpack(&gw) {
                Some(got) => {
                    answered += 1;
                    let want = p.answer(q);
                    if serde_json::to_vec(&got).unwrap() != serde_json::to_vec(&want).unwrap() {
                        diffs_cpu += 1;
                        if diffs_cpu <= 40 {
                            if let Query::Damage { defender, attacker, move_id, state, .. } = q {
                                eprintln!("DIFF {name}[{i}] move {move_id} atk {} {:?}/{:?}/{:?} def {} {:?}/{:?}/{:?} weather {:?} terrain {:?} screens {:?}{:?}  gpu_roll0 {} cpu_roll0 {}",
                                    p.set_desc(attacker.set), attacker.boosts, attacker.status, attacker.hp, p.set_desc(defender.set), defender.boosts, defender.status, defender.hp,
                                    state.weather, state.terrain, state.sides[0], state.sides[1], match &got { Outcome::Computed{answer: ninjask::declared::Answer::Damage{no_crit,..}} => no_crit[0], _=>0}, match &want { Outcome::Computed{answer: ninjask::declared::Answer::Damage{no_crit,..}} => no_crit[0], _=>0});
                            }
                        }
                    }
                }
                None => {
                    abstain += 1;
                    let want = p.answer(q);
                    *cpu_kinds.entry(match want { Outcome::Computed { .. } => "computed", Outcome::Unsupported { .. } => "unsupported", Outcome::Abstain { .. } => "abstain" }).or_insert(0) += 1;
                    if let Query::Damage { attacker, defender, move_id, .. } = q {
                        let why = match twin[O_CODE] {
                            C_ABSTAIN_SET => {
                                let s = if tables.sets[attacker.set as usize][S_FLAGS] & SF_OK == 0 { attacker.set } else { defender.set };
                                format!("set:{}", p.set_why(s))
                            }
                            C_ABSTAIN_MOVE => format!("move:{move_id}"),
                            c => format!("code{c}"),
                        };
                        *abstain_entity.entry(why).or_insert(0) += 1;
                    }
                }
            }
        }
        println!(
            "{name}: {} queries; answered on device {} ({:.1}%), abstained {}; GPU!=twin {}, GPU!=CPU layer {}; codes {:?}; CPU answer of the abstained {:?}",
            qs.len(), answered, 100.0 * answered as f64 / qs.len() as f64, abstain, diffs_twin, diffs_cpu, codes, cpu_kinds
        );
        let mut top: Vec<_> = abstain_entity.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1));
        println!("  top abstention entities: {:?}", &top[..top.len().min(25)]);
        grand.0 += qs.len();
        grand.1 += answered;
        grand.2 += diffs_twin;
        grand.3 += diffs_cpu;
    }
    println!("TOTAL queries {} answered {} twin-diffs {} cpu-diffs {}", grand.0, grand.1, grand.2, grand.3);

    // Throughput on the fresh corpus.
    let mut recs: Vec<[u32; Q_WORDS]> = fresh.iter().map(|q| p.pack_query(q).unwrap()).collect();
    if sort {
        recs.sort_by_key(|r| (r[Q_MV], r[Q_A]));
    }
    let n = recs.len();
    for q in fresh.iter().take(2000) { let _ = p.answer(q); }
    let mut cpu_ms = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        let mut sink = 0usize;
        for q in &fresh {
            if let Outcome::Computed { .. } = p.answer(q) { sink += 1; }
        }
        std::hint::black_box(sink);
        cpu_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let cpu = med(&mut cpu_ms);
    let mut pack_ms = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let r: Vec<[u32; Q_WORDS]> = fresh.iter().map(|q| p.pack_query(q).unwrap()).collect();
        std::hint::black_box(r.len());
        pack_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let pack = med(&mut pack_ms);
    let flatq: Vec<u32> = recs.iter().flatten().copied().collect();
    let (mut h2d, mut ker, mut d2h, mut unp) = (vec![], vec![], vec![], vec![]);
    for _ in 0..9 {
        stream.synchronize().unwrap();
        let t = Instant::now();
        let d_in = stream.clone_htod(&flatq).unwrap();
        stream.synchronize().unwrap();
        h2d.push(t.elapsed().as_secs_f64() * 1e3);
        let mut d_out = stream.alloc_zeros::<u32>(n * OUT_WORDS).unwrap();
        let nn = n as u32;
        let cfg = LaunchConfig { grid_dim: ((nn + 127) / 128, 1, 1), block_dim: (128, 1, 1), shared_mem_bytes: 0 };
        let t = Instant::now();
        let mut lb = stream.launch_builder(&f);
        lb.arg(&d_header).arg(&d_sets).arg(&n_sets).arg(&d_moves).arg(&n_moves).arg(&d_chart).arg(&chart_len).arg(&d_in).arg(&mut d_out).arg(&nn);
        unsafe { lb.launch(cfg).unwrap(); }
        stream.synchronize().unwrap();
        ker.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let out = stream.clone_dtoh(&d_out).unwrap();
        d2h.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let mut ans = 0usize;
        let mut w = [0u32; OUT_WORDS];
        for i in 0..n {
            w.copy_from_slice(&out[i * OUT_WORDS..(i + 1) * OUT_WORDS]);
            if unpack(&w).is_some() { ans += 1; }
        }
        std::hint::black_box(ans);
        unp.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let (h2d, ker, d2h, unp) = (med(&mut h2d), med(&mut ker), med(&mut d2h), med(&mut unp));
    let mut twin_ms = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        let mut o = [0u32; OUT_WORDS];
        let mut sink = 0u32;
        for r in &recs {
            answer(&tables.view(), r, &mut o);
            sink = sink.wrapping_add(o[1]);
        }
        std::hint::black_box(sink);
        twin_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let twin = med(&mut twin_ms);
    // Divergence bound: the same kernel over one answered record repeated (no divergence), and the kernel's register/stack use.
    {
        use cudarc::driver::sys::CUfunction_attribute as A;
        let g = |a| f.get_attribute(a).unwrap_or(-1);
        println!("kernel attributes: regs/thread {}, local bytes/thread {}, const {} B, max threads/block {}",
            g(A::CU_FUNC_ATTRIBUTE_NUM_REGS), g(A::CU_FUNC_ATTRIBUTE_LOCAL_SIZE_BYTES), g(A::CU_FUNC_ATTRIBUTE_CONST_SIZE_BYTES), g(A::CU_FUNC_ATTRIBUTE_MAX_THREADS_PER_BLOCK));
        let one = recs.iter().position(|r| { let mut o=[0u32;OUT_WORDS]; answer(&tables.view(), r, &mut o); o[O_CODE]==0 }).unwrap();
        let uni: Vec<u32> = std::iter::repeat(recs[one]).take(n).flatten().collect();
        let d_in = stream.clone_htod(&uni).unwrap();
        let mut d_out = stream.alloc_zeros::<u32>(n * OUT_WORDS).unwrap();
        let nn = n as u32;
        let cfg = LaunchConfig { grid_dim: ((nn + 127) / 128, 1, 1), block_dim: (128, 1, 1), shared_mem_bytes: 0 };
        let mut v = vec![];
        for _ in 0..9 {
            stream.synchronize().unwrap();
            let t = Instant::now();
            let mut lb = stream.launch_builder(&f);
            lb.arg(&d_header).arg(&d_sets).arg(&n_sets).arg(&d_moves).arg(&n_moves).arg(&d_chart).arg(&chart_len).arg(&d_in).arg(&mut d_out).arg(&nn);
            unsafe { lb.launch(cfg).unwrap(); }
            stream.synchronize().unwrap();
            v.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let u = med(&mut v);
        println!("divergence: kernel on {n} copies of one answered record {:.2} ms (real mix {:.2} ms, sorted-by-move flag: {sort}) => divergence factor {:.2}x", u, ker, ker / u);
    }
    let per = |ms: f64| ms * 1e3 / n as f64;
    println!("\nTHROUGHPUT (NON-IDLE machine, GPU shared with the desktop), {n} fresh queries, sorted by move: {sort}:");
    println!("  CPU declared layer, 1 thread         : {:8.1} ms = {:.3} us/query = {:.3} M q/s", cpu, per(cpu), n as f64 / cpu / 1e3);
    println!("  twin (kernel source on CPU), 1 thread: {:8.1} ms = {:.3} us/query", twin, per(twin));
    println!("  pack (CPU, 1 thread)                 : {:8.1} ms = {:.3} us/query", pack, per(pack));
    println!("  H2D {} MB                            : {:8.1} ms", flatq.len() * 4 / 1_000_000, h2d);
    println!("  kernel                               : {:8.2} ms = {:.4} us/query = {:.1} M q/s", ker, per(ker), n as f64 / ker / 1e3);
    println!("  D2H {} MB                            : {:8.1} ms", n * OUT_WORDS * 4 / 1_000_000, d2h);
    println!("  unpack (CPU, 1 thread)               : {:8.1} ms = {:.3} us/query", unp, per(unp));
    let end = pack + h2d + ker + d2h + unp;
    println!("  GPU path total (serial stages)       : {:8.1} ms = {:.3} us/query = {:.2} M q/s  => {:.1}x the CPU layer on one core", end, per(end), n as f64 / end / 1e3, cpu / end);
    println!("  kernel alone vs CPU layer            : {:.0}x", cpu / ker);
}
