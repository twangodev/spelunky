//! Sprite names for remembered equipment in the HUD and cinematic hands.

pub(super) struct CarriedItemArt {
    pub(super) item_type: &'static str,
    object: &'static str,
    pub(super) held_sprite: &'static str,
}

impl CarriedItemArt {
    const fn new(item_type: &'static str, object: &'static str, held_sprite: &'static str) -> Self {
        Self {
            item_type,
            object,
            held_sprite,
        }
    }

    pub(super) fn by_type(item_type: &str) -> Option<&'static Self> {
        CARRIED_ITEMS
            .iter()
            .find(|item| item.item_type == item_type)
    }

    pub(super) fn by_object(object: &str) -> Option<&'static Self> {
        CARRIED_ITEMS.iter().find(|item| item.object == object)
    }

    pub(super) fn hud_sprite(&self) -> &str {
        if self.item_type == "Bow" {
            "sBowDisp"
        } else {
            self.held_sprite
        }
    }
}

const CARRIED_ITEMS: [CarriedItemArt; 16] = [
    CarriedItemArt::new("Rock", "oRock", "sRock"),
    CarriedItemArt::new("Jar", "oJar", "sJar"),
    CarriedItemArt::new("Skull", "oSkull", "sSkull"),
    CarriedItemArt::new("Fish Bone", "oFishBone", "sFishBone"),
    CarriedItemArt::new("Arrow", "oArrow", "sArrowRight"),
    CarriedItemArt::new("Machete", "oMachete", "sMacheteRight"),
    CarriedItemArt::new("Mattock", "oMattock", "sMattockRight"),
    CarriedItemArt::new("Mattock Head", "oMattockHead", "sMattockHead"),
    CarriedItemArt::new("Pistol", "oPistol", "sPistolRight"),
    CarriedItemArt::new("Web Cannon", "oWebCannon", "sWebCannonR"),
    CarriedItemArt::new("Teleporter", "oTeleporter", "sTeleporter"),
    CarriedItemArt::new("Shotgun", "oShotgun", "sShotgunRight"),
    CarriedItemArt::new("Bow", "oBow", "sBowRight"),
    CarriedItemArt::new("Flare", "oFlare", "sFlare"),
    CarriedItemArt::new("Sceptre", "oSceptre", "sSceptreRight"),
    CarriedItemArt::new("Key", "oKey", "sKeyRight"),
];
