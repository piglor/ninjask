//! SP-Q: the pure device path (`declared::device_core`, the part a GPU runs) against the CPU declared layer.
//!
//! Every damage query of `tests/fixtures/declared/cases.jsonl` is answered by the CPU layer and by the pure path (the CPU twin
//! of the kernel). Where the pure path answers, the two outcomes must serialise to the same bytes; where it abstains, the
//! query is the CPU layer's. Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::device::answer_pure;
use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

fn prober() -> Option<Prober> {
    let json = common::format_export("gen9championsvgc2026regmc")?;
    let mut p = Prober::new(Arc::new(Dex::from_json(&json).expect("the format export loads")));
    let b: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/declared/blockers.json")).unwrap(),
    )
    .unwrap();
    let list = |k: &str| -> std::collections::HashSet<String> {
        b[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
    };
    p.set_ko_blockers(ninjask::declared::KoBlockers { items: list("items"), abilities: list("abilities") });
    Some(p)
}

#[test]
fn the_pure_path_equals_the_cpu_layer_where_it_answers() {
    let Some(mut p) = prober() else { return };
    // The admission the spq-host run wrote (entities the pure path equals the CPU layer on; see spq/README.md).
    let adm: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/declared/spq-admission.json")).unwrap(),
    )
    .unwrap();
    let ids = |k: &str| -> std::collections::HashSet<String> {
        adm[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
    };
    p.set_device_admission(Some(ninjask::declared::device::Admission { abilities: ids("abilities"), items: ids("items") }));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/declared/cases.jsonl");
    let (mut damage, mut answered, mut unsupported) = (0, 0, 0);
    let mut codes = std::collections::BTreeMap::new();
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let sets: Vec<SetSpec> = serde_json::from_value(v["sets"].clone()).unwrap();
        let query: Query = serde_json::from_value(v["query"].clone()).unwrap();
        if !matches!(query, Query::Damage { .. }) {
            continue;
        }
        for (i, s) in sets.iter().enumerate() {
            p.register_set(i as u32, s).unwrap();
        }
        damage += 1;
        let tables = p.device_tables();
        let Some(got) = answer_pure(&p, &tables, &query) else {
            let q = p.pack_query(&query).unwrap();
            let mut out = [0u32; ninjask::declared::device_core::OUT_WORDS];
            ninjask::declared::device_core::answer(&tables.view(), &q, &mut out);
            *codes.entry(out[0]).or_insert(0usize) += 1;
            continue;
        };
        let want = p.answer(&query);
        assert_eq!(
            serde_json::to_vec(&got).unwrap(),
            serde_json::to_vec(&want).unwrap(),
            "{}",
            v["id"]
        );
        answered += 1;
        if matches!(want, ninjask::declared::Outcome::Unsupported { .. }) {
            unsupported += 1;
        }
    }
    eprintln!("abstain codes {codes:?}");
    eprintln!("damage cases {damage}, answered by the pure path {answered} (of which unsupported {unsupported})");
    assert!(damage > 300 && answered > 300, "{damage} {answered}");
}
