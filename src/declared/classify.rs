//! What the damage query leaves to the reference probe.
//!
//! The query runs the battle's own move step ([`crate::battle::Battle::use_move`]), so a move's handlers before the hit need no model here.
//! The one step the engine itself does not play is an abstention.

use crate::battle::{Battle, MonRef};
use crate::dex::types::*;
use crate::kinds::MoveKind;

use super::outcome::Abstain;
use super::Prober;

impl Prober {
    /// Power Herb's `ChargeMove` (a charge move that strikes at once) is not in the engine.
    pub(super) fn instant_charge_gate(
        &self,
        b: &Battle,
        r: MonRef,
        id: MoveId,
    ) -> Result<(), Abstain> {
        let charges = matches!(self.dex.move_kind[id as usize], MoveKind::Charge(_));
        let item = b.mon(r).item;
        if charges && item.is_some_and(|i| self.dex.item(i).id == "powerherb") {
            return Err(Abstain::new(
                "item:powerherb",
                "a charge move's instant charge is not modelled",
            ));
        }
        Ok(())
    }
}
