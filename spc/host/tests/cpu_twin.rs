//! The fork's own turn against the `no_std` slice on 4,000 real-team states: final state and every PRNG draw equal.
use spc_host::{extract::*, harness::*, tables};

#[test]
fn slice_equals_fork_on_4000_states() {
    let w = load();
    let tb = tables::build(&w.dex);
    let t = tb.as_tables();
    let (mut n, mut draws) = (0, 0);
    for id in 0..4000 {
        let Some(c) = case(&w, id, false) else { continue };
        let mut st = c.input;
        spc_core::run_turn(&t, &mut st);
        let d = diff(&st, &c.fork, &c.fork_draws);
        assert!(d.is_empty(), "state {id}: {d:?}");
        n += 1;
        draws += c.fork_draws.len();
    }
    assert!(n > 2500 && draws > 30000, "{n} {draws}");
}

/// Negative controls: the comparison has teeth. A doctored type chart, a doctored Life Orb table and a one-bit PRNG key change
/// each make many states differ from the fork's.
#[test]
fn comparison_detects_doctored_inputs() {
    let w = load();
    let tb = tables::build(&w.dex);
    let mut chart = tb.as_tables();
    let mut doctored = tb.chart.clone();
    for v in doctored.iter_mut() {
        if *v == 1 {
            *v = 0;
        }
    }
    chart.chart = &doctored;
    let t = tb.as_tables();
    let (mut n, mut bad_chart, mut bad_key, mut bad_orb) = (0, 0, 0, 0);
    let mut items = tb.items.clone();
    for it in items.iter_mut() {
        if it.code == spc_core::IT_LIFEORB {
            it.code = spc_core::IT_NONE; // the recoil and the 5324/4096 boost vanish
        }
    }
    let mut orb = tb.as_tables();
    orb.items = &items;
    for id in 0..1500 {
        let Some(c) = case(&w, id, false) else { continue };
        n += 1;
        let mut a = c.input;
        spc_core::run_turn(&chart, &mut a);
        if !diff(&a, &c.fork, &c.fork_draws).is_empty() { bad_chart += 1; }
        let mut b = c.input;
        b.key[0] ^= 1;
        spc_core::run_turn(&t, &mut b);
        if !diff(&b, &c.fork, &c.fork_draws).is_empty() { bad_key += 1; }
        let mut o = c.input;
        spc_core::run_turn(&orb, &mut o);
        if !diff(&o, &c.fork, &c.fork_draws).is_empty() { bad_orb += 1; }
    }
    assert!(bad_chart > n / 10, "chart control: {bad_chart} of {n}");
    assert_eq!(bad_key, n, "key control");
    assert!(bad_orb > n / 20, "Life Orb control: {bad_orb} of {n}");
}
