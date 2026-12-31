//! Unplugging a Ryubing player whose pad is gone: the player's item leaves `input_config`. An item
//! whose pad is not there is given a keyboard when a game starts, so there is no other way to say
//! the player is not there.

use super::CONFIG;
use super::layout::{is_gamepad, item_of};
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::intent::{NativeKey, Value};

/// Removes the item of the player in `slot` from `file`, when it is a pad's and Ryubing does not
/// swap the player's devices by itself. Whether it was removed.
pub(super) fn player(file: &mut OpenFile, slot: usize) -> Result<bool, AdapterError> {
    let name = format!("Player{}", slot + 1);
    if swaps(file, &name)? {
        return Ok(false);
    }
    let mut removed = false;
    // Found again after each removal, which moves the items behind it.
    while let Some(index) = item_of(file, &[&name])? {
        let item = format!("input_config/{index}");
        if !is_gamepad(file, index)? || is_true(file, &item, "enable_dynamic_gamepad_swap")? {
            break;
        }
        let key = NativeKey::new(CONFIG, Some("input_config"), &index.to_string());
        file.codec.unset(&key)?;
        removed = true;
    }
    Ok(removed)
}

/// Whether `player_input_assignments` has Ryubing swap the devices of the player called `name`.
fn swaps(file: &OpenFile, name: &str) -> Result<bool, AdapterError> {
    for index in 0..32 {
        let assignment = format!("player_input_assignments/{index}");
        let key = NativeKey::new(CONFIG, Some(&assignment), "player_index");
        match file.codec.get(&key) {
            Ok(Some(Value::String(found))) if found == name => {
                if is_true(file, &assignment, "enable_dynamic_input_swap")? {
                    return Ok(true);
                }
            }
            Ok(_) => {}
            // Past the end of the list.
            Err(_) => break,
        }
    }
    Ok(false)
}

fn is_true(file: &OpenFile, section: &str, key: &str) -> Result<bool, AdapterError> {
    let key = NativeKey::new(CONFIG, Some(section), key);
    Ok(file.codec.get(&key)? == Some(Value::Boolean(true)))
}
