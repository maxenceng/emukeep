use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::adapters::codec::{self, Format, XmlDocument};

const EMPTY: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n</emulated_controller>\n";

const ROOT: &str = "emulated_controller";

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
