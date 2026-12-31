//! Unplugging a Cemu player whose pad is gone. Cemu 2.6 gives a game a controller for every
//! profile it loads that has a `<type>`, whether its pad is there or not, so an unplugged player
//! is a profile with no `<type>` and no `<controller>`.

use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::adapters::codec::{self, Format, XmlDocument};

const EMPTY: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n</emulated_controller>\n";

const ROOT: &str = "emulated_controller";

/// Empties the profile `file`, when it is a connected controller set to a pad and nothing else.
/// Whether it was.
pub(super) fn profile(file: &mut OpenFile) -> Result<bool, AdapterError> {
    if !is_a_pad(file.codec.render())? {
        return Ok(false);
    }
    let text = if file.original.contains("\r\n") {
        EMPTY.replace('\n', "\r\n")
    } else {
        EMPTY.to_owned()
    };
    file.codec = codec::open(Format::Xml, "controllerProfiles", &text)?;
    Ok(true)
}

/// Whether the profile has a `<type>`, an SDL pad, and nothing else but the motion server a layout
/// writes beside it, which binds nothing.
fn is_a_pad(text: &str) -> Result<bool, AdapterError> {
    let doc = XmlDocument::open("controllerProfiles", text)?;
    if doc.elements_text(Some(ROOT), "type", &[])?.is_empty() {
        return Ok(false);
    }
    let mut pad = false;
    for (index, block) in doc
        .elements_text(Some(ROOT), "controller", &["api"])?
        .into_iter()
        .enumerate()
    {
        match block.first().and_then(Option::as_deref) {
            Some("SDLController") => pad = true,
            Some("DSUController") => {
                let mappings = format!("{ROOT}/controller/{index}/mappings");
                if !doc.elements_text(Some(&mappings), "entry", &[])?.is_empty() {
                    return Ok(false);
                }
            }
            _ => return Ok(false),
        }
    }
    Ok(pad)
}
