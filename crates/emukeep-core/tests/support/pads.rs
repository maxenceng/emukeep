//! Connected pads and bindings for the adapters' tests of `pads`.

use emukeep_core::adapters::{Adapter, BindingFix, Install, PadFacts, StoredBinding};

/// A pad as SDL lists it: the GUID of 32 hexadecimal digits and the name.
pub fn pad(guid: &str, name: &str) -> PadFacts {
    let mut bytes = [0u8; 16];
    for (byte, pair) in bytes.iter_mut().zip(guid.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII"), 16).expect("hex");
    }
    PadFacts {
        guid: bytes,
        name: name.to_owned(),
    }
}

/// A DualShock 4 over Bluetooth, as the Cemu and Azahar fixtures hold it.
pub const DS4_BLUETOOTH: &str = "03008fe54c050000cc09000000006800";
/// The same pad over USB.
pub const DS4_USB: &str = "03008fe54c050000cc09000000016800";

/// The fix of `binding` to the id `members` of `pads` are written as in `install`.
pub fn fix_to(
    adapter: &dyn Adapter,
    install: &Install,
    binding: &StoredBinding,
    pads: &[PadFacts],
    members: &[usize],
) -> BindingFix {
    BindingFix {
        binding: binding.clone(),
        new: adapter
            .written_id(install, pads, members)
            .expect("an id for the pads"),
    }
}
