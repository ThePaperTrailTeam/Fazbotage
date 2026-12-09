//! The guarded memory write. Every state effect writes through it.
//!
//! A write happens only when the game is attached, a table matches the exe,
//! the snapshot is stable, and the frame is the same as in the snapshot.
//! After the write, the guard reads the value back and compares it.

use crate::effect::{Ctx, EffectError, Reject};
use crate::game::GameWatcher;
use crate::memory::addresses::BuildTable;
use crate::memory::resolver::{read_value, write_value};

/// The reason for a build with no address table.
pub const UNKNOWN_BUILD: &str = "unknown_game_build";

fn invalid(why: impl Into<String>) -> EffectError {
    EffectError(why.into())
}

/// Checks that the game can take a state effect now, before any write.
pub fn ready(ctx: &Ctx) -> Result<&GameWatcher, Reject> {
    let game = ctx
        .game
        .as_ref()
        .ok_or_else(|| Reject::InvalidState("the game is not attached".into()))?;
    if !game.state.attached {
        return Err(Reject::InvalidState("the game is not running".into()));
    }
    if game.state.build.is_none() {
        return Err(Reject::InvalidState(UNKNOWN_BUILD.into()));
    }
    if !game.state.stable {
        return Err(Reject::InvalidState("the game is in a transition".into()));
    }
    Ok(game)
}

/// Returns true if the address table of the attached build has a field.
pub fn has_field(game: &mut GameWatcher, field: &str) -> bool {
    game.mem_and_table()
        .is_some_and(|(_, t)| t.fields.contains_key(field))
}

/// Checks that each field is in the address table.
pub fn need_fields(ctx: &Ctx, fields: &[&str]) -> Result<(), Reject> {
    let game = ready(ctx)?;
    let table: Option<&BuildTable> = game.table();
    let table = table.ok_or_else(|| Reject::InvalidState(UNKNOWN_BUILD.into()))?;
    for f in fields {
        if !table.fields.contains_key(*f) {
            return Err(Reject::InvalidState(format!("the address file has no {f}")));
        }
    }
    Ok(())
}

/// Writes one value, then reads it back.
pub fn guarded_write(
    ctx: &mut Ctx,
    field: &str,
    index: u32,
    value: f64,
) -> Result<(), EffectError> {
    let game = ctx
        .game
        .as_mut()
        .ok_or_else(|| invalid("the game is not attached"))?;
    if !game.state.stable {
        return Err(invalid("the game is in a transition"));
    }
    let expected_frame = game.frame();
    let result = {
        let (mem, table) = game.mem_and_table().ok_or_else(|| invalid(UNKNOWN_BUILD))?;
        let def = table
            .fields
            .get(field)
            .ok_or_else(|| invalid(format!("the address file has no {field}")))?;
        let frame_def = table
            .fields
            .get("frame")
            .ok_or_else(|| invalid("the address file has no frame"))?;
        let module = table.module.clone();
        (|| {
            let now_frame = read_value(mem, &module, frame_def, 0)?;
            if Some(now_frame as i32) != expected_frame {
                return Ok(Err(invalid("the game changed screen")));
            }
            write_value(mem, &module, def, index, value)?;
            let back = read_value(mem, &module, def, index)?;
            if (back - value).abs() > 0.5 {
                tracing::error!(
                    field,
                    index,
                    value,
                    back,
                    "the read-back does not match the write"
                );
                return Ok(Err(invalid(
                    "the value did not change. Check the address file.",
                )));
            }
            Ok(Ok(()))
        })()
    };
    match result {
        Ok(inner) => inner,
        Err(e) => {
            game.report(&e);
            Err(invalid(e.to_string()))
        }
    }
}
