use super::CONFIG;
use super::layout::{is_gamepad, item_of};
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::intent::{NativeKey, Value};

pub(super) fn player(file: &mut OpenFile, slot: usize) -> Result<bool, AdapterError> {
    let name = format!("Player{}", slot + 1);
    if swaps(file, &name)? {
        return Ok(false);
    }
    let mut removed = false;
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
            Err(_) => break,
        }
    }
    Ok(false)
}

fn is_true(file: &OpenFile, section: &str, key: &str) -> Result<bool, AdapterError> {
    let key = NativeKey::new(CONFIG, Some(section), key);
    Ok(file.codec.get(&key)? == Some(Value::Boolean(true)))
}
