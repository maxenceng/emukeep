//! Eden's and Azahar's parameter packs: `key:value` fields joined by commas, as one input is
//! written in a Qt config. A pad's pack names `engine:sdl`, the pad's `guid` and its `port`, the
//! number among the pads that share the guid.

/// The `guid` and `port` of an SDL input, or `None` for another engine's, or one with no guid. A
/// port left out is 0, as the emulators read it.
pub(crate) fn sdl_pad(pack: &str) -> Option<(&str, &str)> {
    let mut guid = None;
    let mut port = "0";
    let mut sdl = false;
    for (name, value) in fields(pack) {
        match name {
            "engine" => sdl = value == "sdl",
            "guid" => guid = Some(value),
            "port" => port = value,
            _ => {}
        }
    }
    guid.filter(|_| sdl).map(|guid| (guid, port))
}

/// `pack` with its `guid` and `port` the ones of `pad`, a `guid:<g>,port:<p>` text; every other
/// field stays where it is. A pack with no port gets one at its end, unless it is 0, which a
/// missing one means.
pub(crate) fn with_pad(pack: &str, pad: &str) -> Option<String> {
    let value = |wanted: &str| {
        fields(pad)
            .find(|(name, _)| *name == wanted)
            .map(|(_, v)| v)
    };
    let (guid, port) = (value("guid")?, value("port")?);
    let mut saw_port = false;
    let mut out: Vec<String> = pack
        .split(',')
        .map(|field| match field.split_once(':') {
            Some(("guid", _)) => format!("guid:{guid}"),
            Some(("port", _)) => {
                saw_port = true;
                format!("port:{port}")
            }
            _ => field.to_owned(),
        })
        .collect();
    if !saw_port && port != "0" {
        out.push(format!("port:{port}"));
    }
    Some(out.join(","))
}

fn fields(pack: &str) -> impl Iterator<Item = (&str, &str)> {
    pack.split(',').filter_map(|field| field.split_once(':'))
}
