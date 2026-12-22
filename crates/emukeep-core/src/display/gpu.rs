//! The GPU class and the Steam Deck, read from sysfs.
//!
//! The GPU is the DRM card with a connected connector (`class/drm/cardN-*/status`); with several,
//! the one whose `boot_vga` is 1; with several still, or none, it is unknown. The Deck's own PCI
//! ids come first, NVIDIA (`10de`) is discrete, Intel (`8086`) is integrated at `0000:00:02.0`,
//! where every Intel iGPU sits, and discrete anywhere else (Arc). AMD (`1002`) is integrated when
//! the card's amdgpu hwmon has an `in1_label` reading `vddnb`: the kernel shows that sensor only
//! on APUs (`amdgpu_hwmon_attributes_visible`, since at least 5.10), so an amdgpu hwmon without it
//! is discrete and no amdgpu hwmon is unknown. VRAM size does not tell: an APU's carve-out can be
//! as large as a discrete card's.

use std::fs;
use std::path::Path;

use super::Reading;
use crate::intent::GpuClass;

/// The PCI ids of the Steam Deck's APU.
const DECK_LCD: &str = "1002:163f";
const DECK_OLED: &str = "1002:1435";

/// Where Intel's integrated GPUs sit on the PCI bus.
const INTEL_IGPU_SLOT: &str = "0000:00:02.0";

/// The firmware's product names of a Steam Deck: the LCD and the OLED model.
const DECK_PRODUCTS: [&str; 2] = ["Jupiter", "Galileo"];

fn text(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// The trimmed text of `path`, `None` when there is no such file, and why when it cannot be read.
fn text_or_why(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text.trim().to_owned())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("{} cannot be read: {err}", path.display())),
    }
}

/// Whether the firmware says this is a Steam Deck: board vendor Valve, product Jupiter or Galileo.
pub(super) fn is_steam_deck(sysfs: &Path) -> bool {
    let dmi = sysfs.join("devices/virtual/dmi/id");
    text(&dmi.join("board_vendor")).as_deref() == Some("Valve")
        && text(&dmi.join("product_name"))
            .is_some_and(|name| DECK_PRODUCTS.contains(&name.as_str()))
}

/// The GPU class of the card that drives a display.
pub(super) fn class(sysfs: &Path) -> Reading<GpuClass> {
    let unknown = |reason: String| Reading::Unknown(reason);
    let drm = sysfs.join("class/drm");
    let entries = match fs::read_dir(&drm) {
        Ok(entries) => entries,
        Err(err) => return unknown(format!("{} cannot be read: {err}", drm.display())),
    };
    let mut cards: Vec<String> = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((card, _connector)) = name.split_once('-') else {
            continue;
        };
        let connected = text(&entry.path().join("status")).as_deref() == Some("connected");
        if connected && card.starts_with("card") && !cards.iter().any(|known| known == card) {
            cards.push(card.to_owned());
        }
    }
    cards.sort();
    let card = match cards.as_slice() {
        [] => {
            return unknown("no DRM connector is connected, so no GPU drives a display".to_owned());
        }
        [card] => card.clone(),
        several => {
            let boot: Vec<&String> = several
                .iter()
                .filter(|card| {
                    text(&drm.join(card).join("device/boot_vga")).as_deref() == Some("1")
                })
                .collect();
            match boot.as_slice() {
                [card] => (*card).clone(),
                _ => {
                    return unknown(format!(
                        "{} drive a display and `boot_vga` does not pick one",
                        several.join(" and ")
                    ));
                }
            }
        }
    };
    of_card(&drm.join(&card).join("device"), &card)
}

fn of_card(device: &Path, card: &str) -> Reading<GpuClass> {
    let uevent = match text_or_why(&device.join("uevent")) {
        Ok(uevent) => uevent.unwrap_or_default(),
        Err(why) => return Reading::Unknown(format!("the PCI id of {card} is not known: {why}")),
    };
    let field = |name: &str| {
        uevent
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .map(str::to_lowercase)
    };
    let Some(id) = field("PCI_ID") else {
        return Reading::Unknown(format!("{card} has no PCI id in its uevent"));
    };
    match id.as_str() {
        DECK_LCD => return Reading::Known(GpuClass::DeckLcd),
        DECK_OLED => return Reading::Known(GpuClass::DeckOled),
        _ => {}
    }
    match id.split(':').next() {
        Some("10de") => Reading::Known(GpuClass::Discrete),
        Some("8086") => match field("PCI_SLOT_NAME").as_deref() {
            Some(INTEL_IGPU_SLOT) => Reading::Known(GpuClass::Integrated),
            Some(_) => Reading::Known(GpuClass::Discrete),
            None => Reading::Unknown(format!(
                "{card} is an Intel GPU with no PCI slot in its uevent, so an integrated one cannot be told from a discrete one"
            )),
        },
        Some("1002") => amd(device, card),
        _ => Reading::Unknown(format!("{card} has PCI id {id}, whose vendor is not known")),
    }
}

/// An AMD card is integrated when its amdgpu hwmon has the northbridge voltage sensor.
fn amd(device: &Path, card: &str) -> Reading<GpuClass> {
    let hwmon = device.join("hwmon");
    let amdgpu = fs::read_dir(&hwmon).ok().and_then(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| text(&path.join("name")).as_deref() == Some("amdgpu"))
    });
    let Some(path) = amdgpu else {
        return Reading::Unknown(format!(
            "{card} is an AMD GPU with no amdgpu hwmon, so an APU cannot be told from a discrete card"
        ));
    };
    // The sensor's absence is what says discrete; a label that cannot be read says nothing.
    match text_or_why(&path.join("in1_label")) {
        Ok(Some(label)) if label == "vddnb" => Reading::Known(GpuClass::Integrated),
        Ok(_) => Reading::Known(GpuClass::Discrete),
        Err(why) => Reading::Unknown(format!(
            "{card} is an AMD GPU whose northbridge sensor cannot be read, so an APU cannot be told from a discrete card: {why}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sysfs tree under a temp dir.
    struct Sys(tempfile::TempDir);

    impl Sys {
        fn new() -> Self {
            Self(tempfile::tempdir().expect("temp dir"))
        }

        fn put(&self, path: &str, text: &str) {
            let path = self.0.path().join(path);
            fs::create_dir_all(path.parent().expect("a parent")).expect("create the folder");
            fs::write(path, text).expect("write the file");
        }

        /// A card with a connected connector, as the kernel shows it.
        fn card(&self, card: &str, pci_id: &str, slot: &str) {
            self.put(&format!("class/drm/{card}-DP-1/status"), "connected\n");
            self.put(
                &format!("class/drm/{card}/device/uevent"),
                &format!("DRIVER=x\nPCI_ID={pci_id}\nPCI_SLOT_NAME={slot}\n"),
            );
        }

        fn hwmon(&self, card: &str, name: &str, in1_label: Option<&str>) {
            let dir = format!("class/drm/{card}/device/hwmon/hwmon4");
            self.put(&format!("{dir}/name"), &format!("{name}\n"));
            if let Some(label) = in1_label {
                self.put(&format!("{dir}/in1_label"), &format!("{label}\n"));
            }
        }

        fn class(&self) -> Reading<GpuClass> {
            class(self.0.path())
        }
    }

    #[test]
    fn intel_is_integrated_at_the_one_slot_every_igpu_sits_in() {
        let sys = Sys::new();
        sys.card("card0", "8086:46A6", "0000:00:02.0");

        assert_eq!(sys.class(), Reading::Known(GpuClass::Integrated));
    }

    #[test]
    fn intel_anywhere_else_is_discrete() {
        let sys = Sys::new();
        sys.card("card1", "8086:56A0", "0000:03:00.0");

        assert_eq!(sys.class(), Reading::Known(GpuClass::Discrete));
    }

    #[test]
    fn amd_with_the_northbridge_voltage_sensor_is_an_apu() {
        let sys = Sys::new();
        sys.card("card0", "1002:1681", "0000:06:00.0");
        sys.hwmon("card0", "amdgpu", Some("vddnb"));

        assert_eq!(sys.class(), Reading::Known(GpuClass::Integrated));
    }

    #[test]
    fn amd_with_an_amdgpu_hwmon_and_no_such_sensor_is_discrete() {
        let sys = Sys::new();
        sys.card("card0", "1002:73bf", "0000:03:00.0");
        sys.hwmon("card0", "amdgpu", Some("vddgfx"));

        assert_eq!(sys.class(), Reading::Known(GpuClass::Discrete));

        let bare = Sys::new();
        bare.card("card0", "1002:73bf", "0000:03:00.0");
        bare.hwmon("card0", "amdgpu", None);
        assert_eq!(bare.class(), Reading::Known(GpuClass::Discrete));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_unknown_and_never_a_known_class() {
        // A directory where the kernel puts a file reads as an error that is not "not found".
        let label = Sys::new();
        label.card("card0", "1002:73bf", "0000:03:00.0");
        label.hwmon("card0", "amdgpu", None);
        fs::create_dir_all(
            label
                .0
                .path()
                .join("class/drm/card0/device/hwmon/hwmon4/in1_label"),
        )
        .expect("a folder");
        let class = label.class();
        assert!(
            class
                .reason()
                .is_some_and(|why| why.contains("northbridge sensor cannot be read")),
            "{class:?}"
        );

        let uevent = Sys::new();
        uevent.put("class/drm/card0-DP-1/status", "connected\n");
        fs::create_dir_all(uevent.0.path().join("class/drm/card0/device/uevent"))
            .expect("a folder");
        let class = uevent.class();
        assert!(
            class
                .reason()
                .is_some_and(|why| why.contains("cannot be read")),
            "{class:?}"
        );
    }

    #[test]
    fn intel_with_no_pci_slot_is_unknown() {
        let sys = Sys::new();
        sys.put("class/drm/card0-DP-1/status", "connected\n");
        sys.put("class/drm/card0/device/uevent", "PCI_ID=8086:46A6\n");

        let class = sys.class();

        assert!(
            class
                .reason()
                .is_some_and(|why| why.contains("no PCI slot")),
            "{class:?}"
        );
    }

    #[test]
    fn amd_with_no_amdgpu_hwmon_is_unknown_with_a_reason() {
        let sys = Sys::new();
        sys.card("card0", "1002:73bf", "0000:03:00.0");
        // Another driver's hwmon is not the amdgpu one.
        sys.hwmon("card0", "k10temp", Some("vddnb"));

        let class = sys.class();

        assert!(
            class
                .reason()
                .is_some_and(|why| why.contains("no amdgpu hwmon")),
            "{class:?}"
        );
    }

    #[test]
    fn nvidia_is_discrete_and_the_decks_ids_come_first() {
        let nvidia = Sys::new();
        nvidia.card("card0", "10DE:2484", "0000:01:00.0");
        assert_eq!(nvidia.class(), Reading::Known(GpuClass::Discrete));

        // The Deck's APU would be integrated by its hwmon; its id says what it is.
        let lcd = Sys::new();
        lcd.card("card0", "1002:163F", "0000:04:00.0");
        lcd.hwmon("card0", "amdgpu", Some("vddnb"));
        assert_eq!(lcd.class(), Reading::Known(GpuClass::DeckLcd));

        let oled = Sys::new();
        oled.card("card0", "1002:1435", "0000:04:00.0");
        assert_eq!(oled.class(), Reading::Known(GpuClass::DeckOled));
    }

    #[test]
    fn the_card_with_a_connected_connector_is_the_one_asked() {
        let sys = Sys::new();
        sys.put("class/drm/card0-HDMI-A-1/status", "disconnected\n");
        sys.put(
            "class/drm/card0/device/uevent",
            "PCI_ID=10DE:2484\nPCI_SLOT_NAME=0000:01:00.0\n",
        );
        sys.card("card1", "8086:46A6", "0000:00:02.0");

        assert_eq!(sys.class(), Reading::Known(GpuClass::Integrated));
    }

    #[test]
    fn with_several_connected_cards_boot_vga_picks_and_otherwise_it_is_unknown() {
        let sys = Sys::new();
        sys.card("card0", "8086:46A6", "0000:00:02.0");
        sys.card("card1", "10DE:2484", "0000:01:00.0");
        let unresolved = sys.class();
        assert!(
            unresolved
                .reason()
                .is_some_and(|why| why.contains("card0 and card1")),
            "{unresolved:?}"
        );

        sys.put("class/drm/card1/device/boot_vga", "1\n");
        assert_eq!(sys.class(), Reading::Known(GpuClass::Discrete));
    }

    #[test]
    fn no_connected_connector_is_unknown_with_a_reason() {
        let sys = Sys::new();
        sys.put("class/drm/card0-DP-1/status", "disconnected\n");

        assert!(
            sys.class()
                .reason()
                .is_some_and(|why| why.contains("connected"))
        );
        assert!(Sys::new().class().reason().is_some());
    }

    #[test]
    fn the_deck_is_told_by_the_firmware_vendor_and_product() {
        for (vendor, product, deck) in [
            ("Valve", "Jupiter", true),
            ("Valve", "Galileo", true),
            ("Valve", "Index", false),
            ("Other", "Jupiter", false),
        ] {
            let sys = Sys::new();
            sys.put(
                "devices/virtual/dmi/id/board_vendor",
                &format!("{vendor}\n"),
            );
            sys.put(
                "devices/virtual/dmi/id/product_name",
                &format!("{product}\n"),
            );
            assert_eq!(is_steam_deck(sys.0.path()), deck, "{vendor} {product}");
        }
        assert!(!is_steam_deck(Sys::new().0.path()));
    }
}
