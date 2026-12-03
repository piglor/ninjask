//! Spike SP-F: dump the inputs of the damage formula that the committed declared-layer cases make
//! (`cargo test --features spf-capture --test spf_capture`, output path in `SPF_OUT`).
#![cfg(feature = "spf-capture")]

mod common;
use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::moves::damage::capture::RECORDS;
use ninjask::Dex;
use serde_json::Value;

#[test]
fn dump_damage_inputs() {
    let Some(json) = common::format_export("gen9championsvgc2026regmc") else { return };
    let mut p = Prober::new(Arc::new(Dex::from_json(&json).unwrap()));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/declared/cases.jsonl");
    let mut out: Vec<u32> = Vec::new();
    let mut n = 0usize;
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let sets: Vec<SetSpec> = serde_json::from_value(v["sets"].clone()).unwrap();
        let query: Query = serde_json::from_value(v["query"].clone()).unwrap();
        for (i, s) in sets.iter().enumerate() {
            if p.register_set(i as u32, s).is_err() {
                continue;
            }
        }
        RECORDS.with(|r| r.borrow_mut().clear());
        let _ = p.answer(&query);
        RECORDS.with(|r| {
            for (b, m) in r.borrow().iter() {
                let (sn, sd) = m.stab.unwrap_or((0, 1));
                out.extend_from_slice(&[
                    b[0], b[1], b[2], b[3], m.spread as u32, m.parental_bond as u32, m.weather.0,
                    m.weather.1, m.crit as u32, m.roll, sn, sd, m.type_mod as u32,
                    m.burned_physical as u32, m.final_mod.0, m.bypass_protect as u32,
                ]);
                n += 1;
            }
        });
    }
    let bytes: Vec<u8> = out.iter().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(std::env::var("SPF_OUT").unwrap(), bytes).unwrap();
    eprintln!("captured {n} records");
}
