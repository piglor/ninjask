use ninjask::kinds::*;
use ninjask::Dex;
fn main() {
    let dex = Dex::from_json(&std::fs::read_to_string("../data/derived/format/gen9championsvgc2026regmc.json").unwrap()).unwrap();
    println!("types {} moves {} items {} abilities {}", dex.type_names.len(), dex.moves.len(), dex.items.len(), dex.abilities.len());
    let n_none = dex.ability_kind.iter().filter(|k| **k == AbilityKind::None).count();
    println!("ability kind None: {}", n_none);
    for (i, k) in dex.ability_kind.iter().enumerate() { if matches!(k, AbilityKind::Technician|AbilityKind::Adaptability|AbilityKind::ThickFat) || dex.abilities[i].id=="noability" { println!("{} {} {:?}", i, dex.abilities[i].id, k); } }
    for (i, k) in dex.item_kind.iter().enumerate() { if matches!(k, ItemKind::LifeOrb|ItemKind::Leftovers) { println!("item {} {} {:?}", i, dex.items[i].id, k); } }
    let nt = dex.item_kind.iter().filter(|k| matches!(k, ItemKind::TypeBoost(_))).count();
    println!("type boost items {nt}");
    let plain = dex.moves.iter().enumerate().filter(|(i, m)| dex.move_kind[*i] == MoveKind::Plain && m.category != ninjask::dex::types::Category::Status).count();
    println!("plain damaging moves {plain}");
    // plain predicate
    let ok = |m: &ninjask::dex::Move| m.target == ninjask::dex::types::Target::Normal && m.secondaries.is_empty() && m.drain.is_none() && m.recoil.is_none() && m.multihit.is_none() && m.self_boosts.is_none() && m.self_volatile.is_none() && m.boosts.is_none() && m.status.is_none() && m.volatile_status.is_none() && !m.will_crit && m.fixed_damage.is_none() && m.ohko.is_none() && !m.self_switch && !m.force_switch && !m.breaks_protect && !m.smart_target && m.override_offensive_stat.is_none() && m.override_defensive_stat.is_none() && !m.offensive_pokemon_is_target && m.self_boost_after.is_none() && !m.ignore_defensive && !m.ignore_evasion && !m.thaws_target && m.heal.is_none() && !m.has_sheer_force_boost;
    let sel: Vec<_> = dex.moves.iter().enumerate().filter(|(i, m)| dex.move_kind[*i] == MoveKind::Plain && m.category != ninjask::dex::types::Category::Status && ok(m)).collect();
    println!("slice-plain moves {}", sel.len());
    for (_, m) in sel.iter().take(40) { print!("{}({} {} acc{:?} p{} cr{} cb:{:?}) ", m.id, m.base_power, dex.type_names[m.type_ as usize], m.accuracy, m.priority, m.crit_ratio, m.callbacks); }
    println!();
}
