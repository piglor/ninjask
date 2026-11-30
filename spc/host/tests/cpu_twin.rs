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
