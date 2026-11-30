//! The app's Light row (`led.resting.*`, Fourth on #1396) and its faces row
//! (`led.faces.*`) on this lamp's light. V1's resting light is any
//! `[r, g, b]`; this lamp's is the person's own light (`lamp_msgs::Light`):
//! on or off, a colour, a brightness of ten steps, what the ring rests in
//! between turns. A colour the app sends is kept as it is: its hue is the
//! light's own `tint` (one of the named colours only when it is exactly
//! that). Its brightness is read as V1's app made it, one of five levels
//! (the level its brightest channel reaches, rounded up), each drawn at its
//! old step (`Light::LEGACY_STEPS`), so an app made for five levels lights
//! the lamp exactly as it always did (the first builder's answer to Q1 on
//! #8870); an app that says a `level` from 1 to 10 asks for that step. The
//! app is told the light back in V1's shape (`docs/mqtt.md`,
//! `led.resting.*`), its colour at its level of five as before, with what
//! this lamp takes: any colour, ten levels, and the step itself in
//! `light`. The faces of listening, thinking and speaking are the person's
//! too, in colour and brightness (`lamp_msgs::LightFaces`).
use lamp_msgs::{FaceLook, Light, LightFaces};
use serde_json::{Map, Value, json};

/// How the ring moves while a light is on: a slow breath, never a still
/// disc (`ring_face`'s levels).
const ON_EFFECT: &str = "breathing";
/// V1's look for a light that is off.
const OFF_EFFECT: &str = "solid";

/// What the lamp takes for a colour: any `[r, g, b]`, kept as sent. Said in
/// `led.resting.get` and `led.faces.get`, so an app that reads it knows the
/// lamp keeps the colour chosen; a lamp that says nothing is the one with
/// ten named colours.
const COLOURS: &str = "any";

/// The faces the app may set, resting first: resting is the person's light.
pub const FACES: [&str; 4] = ["resting", "listening", "thinking", "speaking"];

/// The light before anyone has asked for one: on, warm, at its lowest, as
/// the ring starts (`ring_light::first`). The app's "default".
pub fn first() -> Light {
    Light {
        on: true,
        colour: "warm".into(),
        level: 1,
        tint: None,
        step: None,
    }
}

/// Whether `light` is the light the lamp starts with ([`first`]), as a
/// person sees it: on, its colour, and its step now, however that step was
/// written. The same light sent back as the app's colour is stored at its
/// step (`step: Some(2)`), and one the voice moved dimmer and back is too;
/// both are still the default (the Reviewer-lead's P3 on #8870, the way
/// addons' `same_light` compares).
fn is_first(light: &Light) -> bool {
    let first = first();
    light.on == first.on
        && light.colour == first.colour
        && light.tint == first.tint
        && light.step_now() == first.step_now()
}

/// A light's colour as `[r, g, b]` with the brightest channel at 255: its
/// own, or its name's.
fn hue(light: &Light) -> Option<[u8; 3]> {
    light.tint.or_else(|| {
        Light::tint_of(&light.colour).map(|tint| tint.map(|share| (share * 255.0).round() as u8))
    })
}

/// The light as V1's app is told it: its colour at its level's share of
/// 255, the level of five at or under its step (`Light::level_of`), as the
/// lamp told it before the ten steps (16605's `rgb`, the same arithmetic),
/// so an app made for five levels shows what it always showed. One that is
/// off is black, as V1 shows it.
pub fn rgb(light: &Light) -> [u8; 3] {
    let shares = match light.tint {
        Some(own) => own.map(|channel| f32::from(channel) / 255.0),
        None => match Light::tint_of(&light.colour) {
            Some(shares) => shares,
            None => return [0; 3],
        },
    };
    if !light.on {
        return [0; 3];
    }
    let level = Light::level_of(light.step_now()).min(Light::BRIGHTEST);
    let share = f32::from(level) / f32::from(Light::BRIGHTEST);
    shares.map(|channel| (channel * share * 255.0).round() as u8)
}

/// The light a hue and a step make, on: named when the hue is exactly a
/// named colour's, with its own `tint` and the nearest name otherwise.
fn light_of(hue: [u8; 3], step: u8) -> Option<Light> {
    let (name, exact) = Light::nearest_name(hue)?;
    let tint = Light::scaled(hue)?;
    Some(
        Light {
            on: true,
            colour: name.to_owned(),
            level: 1,
            tint: (!exact).then_some(tint),
            step: None,
        }
        .at_step(step.clamp(1, Light::STEPS)),
    )
}

/// The light V1's app means by a colour: its hue kept, at the level of
/// five its brightest channel reaches, rounded up so a faint colour is the
/// lowest level and not off, exactly as 16605 read it; that level is drawn
/// at its old step (`Light::LEGACY_STEPS`), so it looks as it always did.
/// Kept as a level, with no `step`: a named colour is the message it always
/// was. `None` for black, which V1 keeps as off.
pub fn nearest(rgb: [u8; 3]) -> Option<Light> {
    let brightest = rgb.into_iter().max().unwrap_or(0);
    if brightest == 0 {
        return None;
    }
    let level = (u32::from(brightest) * u32::from(Light::BRIGHTEST)).div_ceil(255) as u8;
    let (name, exact) = Light::nearest_name(rgb)?;
    let tint = Light::scaled(rgb)?;
    Some(Light {
        on: true,
        colour: name.to_owned(),
        level: level.clamp(1, Light::BRIGHTEST),
        tint: (!exact).then_some(tint),
        step: None,
    })
}

/// The `level` an app that has ten steps may send beside its colour, from 1
/// to 10: then the colour is its hue alone, at that step. None when it
/// sends none, an app made for five levels.
fn step_sent(data: &Value) -> Result<Option<u8>, String> {
    let Some(level) = data.get("level") else {
        return Ok(None);
    };
    level
        .as_u64()
        .and_then(|level| u8::try_from(level).ok())
        .filter(|level| (1..=Light::STEPS).contains(level))
        .map(Some)
        .ok_or_else(|| format!("level must be a whole number from 1 to {}", Light::STEPS))
}

/// The light a `custom` colour (or a preview) asks for over `now`: the
/// light now when it is the colour the app was told for it (a page that
/// saves what it read never moves a light, a step of the ten included);
/// at a `level` of ten when one is sent; else V1's reading ([`nearest`]).
/// `None` for black.
fn sent(data: &Value, now: &Light) -> Result<Option<Light>, String> {
    let rgb_sent = colour(data)?;
    let step = step_sent(data)?;
    if rgb_sent == [0; 3] {
        return Ok(None);
    }
    Ok(match step {
        Some(step) => light_of(rgb_sent, step),
        None if now.on && rgb(now) == rgb_sent => Some(now.clone()),
        None => nearest(rgb_sent),
    })
}

/// The name of the light's colour when it is one: its own when the light
/// has no colour of its own, or when that colour is exactly a named one's.
fn named(light: &Light) -> Option<&str> {
    match light.tint {
        None => Some(&light.colour),
        Some(tint) => Light::nearest_name(tint)
            .filter(|(_, exact)| *exact)
            .map(|(name, _)| name),
    }
}

/// V1's snapshot of the resting light (`GET /led/resting`) for `shown`:
/// the choice (`off`, `default` while it is the light the lamp starts with,
/// else `custom` with its colour), the default look and the look in
/// effect. `light` is the light by its own names, which V1 has not, `name`
/// the colour's name when it is one there is, and `colours` and `levels`
/// what this lamp takes.
pub fn snapshot(shown: &Light) -> Value {
    let mode = if !shown.on {
        "off"
    } else if is_first(shown) {
        "default"
    } else {
        "custom"
    };
    let effect = if shown.on { ON_EFFECT } else { OFF_EFFECT };
    json!({
        "mode": mode,
        "color": (mode == "custom").then(|| rgb(shown)),
        "default": {"effect": ON_EFFECT, "color": rgb(&first())},
        "effective": {"effect": effect, "color": rgb(shown)},
        "light": shown,
        "name": named(shown),
        "colours": COLOURS,
        "levels": Light::STEPS,
    })
}

/// An `[r, g, b]` with channels 0-255, as V1 checks it.
pub fn colour(data: &Value) -> Result<[u8; 3], String> {
    let channels = data
        .get("color")
        .and_then(Value::as_array)
        .filter(|channels| channels.len() == 3)
        .ok_or("color must be [r, g, b]")?;
    let mut rgb = [0u8; 3];
    for (slot, channel) in rgb.iter_mut().zip(channels) {
        *slot = channel
            .as_u64()
            .and_then(|channel| u8::try_from(channel).ok())
            .ok_or("color channels must be 0-255")?;
    }
    Ok(rgb)
}

/// The light `led.resting.set` asks for, from what is shown now (`now`,
/// the light the lamp starts with when that is not known): `default` is
/// that light, `off` keeps the colour and the brightness, `custom` is its
/// colour as sent, at V1's level of five or at a `level` of ten when one is
/// sent ([`sent`]), and black is off, as V1 keeps it.
pub fn chosen(data: &Value, now: Option<&Light>) -> Result<Light, String> {
    let now = now.cloned().unwrap_or_else(first);
    match data.get("mode").and_then(Value::as_str) {
        Some("default") => Ok(first()),
        Some("off") => Ok(Light { on: false, ..now }),
        Some("custom") => Ok(sent(data, &now)?.unwrap_or(Light { on: false, ..now })),
        other => Err(format!(
            "mode must be default, off or custom (got {:?})",
            other.unwrap_or("")
        )),
    }
}

/// The light `led.resting.preview` shows for a while: its colour as a
/// `custom` one would be ([`sent`]), or the light off for black.
pub fn previewed(data: &Value, now: Option<&Light>) -> Result<Light, String> {
    let now = now.cloned().unwrap_or_else(first);
    Ok(sent(data, &now)?.unwrap_or(Light { on: false, ..now }))
}

/// A face's own colour as the app sees it: the lamp's default for it.
fn default_hue(face: &str) -> [u8; 3] {
    let at = LightFaces::NAMES
        .iter()
        .position(|name| *name == face)
        .unwrap_or(0);
    LightFaces::DEFAULT_TINTS[at].map(|share| (share * 255.0).round() as u8)
}

/// What `led.faces.get` and `led.faces.set` answer: each face as its colour
/// (`[r, g, b]`, the colour alone, brightest channel at 255), its `level`
/// from 1 to `levels`, and whether it is the lamp's own (`default`); the
/// resting face is the person's light, with `on` too. And `colours` and
/// `levels`, what this lamp takes.
pub fn faces_snapshot(light: &Light, faces: &LightFaces) -> Value {
    let mut out = Map::new();
    out.insert(
        "resting".into(),
        json!({
            "color": hue(light).unwrap_or([255, 140, 0]),
            "level": light.step_now(),
            "on": light.on,
            "default": is_first(light),
        }),
    );
    for name in LightFaces::NAMES {
        let look = faces.look(name).flatten();
        out.insert(
            name.into(),
            json!({
                "color": look.map_or_else(|| default_hue(name), |look| look.tint),
                "level": look.map_or(Light::STEPS, |look| look.level),
                "default": look.is_none(),
            }),
        );
    }
    json!({"colours": COLOURS, "levels": Light::STEPS, "faces": out})
}

/// One face's look from what the app sent: `{"color": [r, g, b], "level":
/// N}`, the colour kept as its hue (its brightest channel scaled to 255).
fn look(face: &str, data: &Value) -> Result<FaceLook, String> {
    let tint = Light::scaled(colour(data)?).ok_or_else(|| {
        format!("{face}: a colour that is not black, its brightness is the level")
    })?;
    let level = data
        .get("level")
        .and_then(Value::as_u64)
        .and_then(|level| u8::try_from(level).ok())
        .filter(|level| (1..=Light::STEPS).contains(level))
        .ok_or_else(|| {
            format!(
                "{face}: level must be a whole number from 1 to {}",
                Light::STEPS
            )
        })?;
    Ok(FaceLook { tint, level })
}

/// What `led.faces.set` asks for, from the faces and the light now: the
/// faces named, each `"default"` (the lamp's own, and for resting the light
/// the lamp starts with) or `{"color", "level"}`; the faces not named stay.
/// The light to ask for is none when resting is not named.
pub fn faces_chosen(
    data: &Value,
    faces: LightFaces,
) -> Result<(Option<Light>, LightFaces), String> {
    let given = data.as_object().filter(|given| !given.is_empty()).ok_or(
        "led.faces.set takes {<face>: {\"color\": [r, g, b], \"level\": N} or \"default\"} for resting, listening, thinking or speaking",
    )?;
    let (mut light, mut faces) = (None, faces);
    for (face, value) in given {
        if !FACES.contains(&face.as_str()) {
            return Err(format!("{face:?} is not a face: {}", FACES.join(", ")));
        }
        let own = match value {
            Value::String(word) if word == "default" => None,
            Value::Object(_) => Some(look(face, value)?),
            _ => {
                return Err(format!(
                    "{face}: {{\"color\": [r, g, b], \"level\": N}} or \"default\""
                ));
            }
        };
        if face == "resting" {
            light = Some(match own {
                None => first(),
                Some(own) => light_of(own.tint, own.level).ok_or("resting: not black")?,
            });
        } else {
            faces = faces.with(face, own).unwrap_or(faces);
        }
    }
    Ok((light, faces))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(on: bool, colour: &str, level: u8) -> Light {
        Light {
            on,
            colour: colour.into(),
            level,
            tint: None,
            step: None,
        }
    }

    fn stepped(colour: &str, step: u8) -> Light {
        light(true, colour, 1).at_step(step)
    }

    fn custom(rgb: [u8; 3]) -> Value {
        json!({"mode": "custom", "color": rgb})
    }

    /// Every light there is, told to the app as a colour and sent back as
    /// that colour, is the same light: a page that shows what it read and
    /// saves it unchanged never moves the lamp's light. Seventeen named
    /// colours at the five levels and at the ten steps, and a colour of the
    /// owner's own at the ten steps, through a save and a preview.
    #[test]
    fn each_light_read_and_saved_unchanged_is_the_same_light() {
        let own = |step| Light {
            tint: Some([38, 255, 115]),
            ..stepped("green", step)
        };
        let mut lights = Vec::new();
        for colour in Light::COLOURS.into_iter().chain(Light::SOFT_COLOURS) {
            lights.extend((1..=Light::BRIGHTEST).map(|level| light(true, colour, level)));
            lights.extend((1..=Light::STEPS).map(|step| stepped(colour, step)));
        }
        lights.extend((1..=Light::STEPS).map(own));
        for lit in lights {
            let told = snapshot(&lit)["effective"]["color"].clone();
            let data = json!({"mode": "custom", "color": told});
            assert_eq!(chosen(&data, Some(&lit)), Ok(lit.clone()), "{lit:?}");
            assert_eq!(previewed(&data, Some(&lit)), Ok(lit.clone()), "{lit:?}");
        }
    }

    /// 16605's `rgb` and `nearest`, the arithmetic that build (lampos-arm64
    /// run 16605 on lamp-voice, commit
    /// a94c2d00bacfa1135eecbbdc284e1abfc6b95e3f, `crates/cloud/src/light.rs`)
    /// told the app and read its colour with: a tint at its level's share of
    /// 255, and a colour at the level its brightest channel reaches, rounded
    /// up.
    fn rgb_16605(colour: &str, level: u8) -> [u8; 3] {
        let (_, tint) = Light::TINTS
            .iter()
            .find(|(name, _)| *name == colour)
            .unwrap();
        let share = f32::from(level) / 5.0;
        tint.map(|channel| (channel * share * 255.0).round() as u8)
    }
    fn level_16605(rgb: [u8; 3]) -> u8 {
        let brightest = rgb.into_iter().max().unwrap();
        ((u32::from(brightest) * 5).div_ceil(255) as u8).clamp(1, 5)
    }

    /// The ring's resting frames for six seconds from a fresh face, every
    /// pixel of every frame folded into one FNV-1a digest.
    fn ring_digest(lit: lamp_voice::ring_face::Lit, ceiling: u8) -> u64 {
        use lamp_voice::ring_face::{Face, Mood};
        let mut face = Face::new();
        face.light(lit);
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for frame in 0..300u64 {
            for pixel in face.render(Mood::Resting, 0, frame * 20_000, ceiling) {
                for byte in [pixel.red, pixel.green, pixel.blue] {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        hash
    }

    /// The digests [`ring_digest`] gave on 16605 (run, as this file has it,
    /// in a checkout of commit a94c2d00ba against that build's
    /// `lamp_voice::ring_face`, `Lit::of(true, colour, level)`, the ring as
    /// it drew a light kept at a level) for
    /// each of the ten colours, in `Light::COLOURS`' order, at levels 1 to 5,
    /// each under the ceilings 24 (the night's), 48 and 255.
    const RING_16605: [(&str, [u64; 15]); 10] = [
        (
            "yellow",
            [
                0x7c1b_ba80_56fa_8497,
                0x5f20_0190_0bee_65dd,
                0xe0dc_e134_c065_d5cc,
                0xe3bc_9ab9_776d_ab17,
                0x0c92_d378_ae3f_13c5,
                0x3b18_6033_94db_07ed,
                0x1c58_bfae_ee38_0d55,
                0xc500_58b9_3652_88ee,
                0x504d_bb0e_7ab6_72c1,
                0x2ea6_3776_d7bb_f42f,
                0x936b_d007_523c_ad85,
                0x21a8_73e0_de1c_888a,
                0xe5c9_d6c6_e27d_6459,
                0x6bc3_1053_7a8f_ea36,
                0x808a_eaec_52ba_8412,
            ],
        ),
        (
            "red",
            [
                0x7373_7e24_5339_eb0c,
                0xb457_c1a6_a020_ded4,
                0x07b7_ff55_1757_32c0,
                0xf122_aa83_ce7c_1d11,
                0x9f19_1d8c_2336_11db,
                0x9a2f_7ab3_cb7d_109c,
                0xf77c_c272_3f3e_e3ec,
                0xb2f6_7898_d396_7f4c,
                0x4be4_f4fc_75cb_75ff,
                0x661c_6900_c774_bec7,
                0x6295_113e_43dc_4bbf,
                0x179f_ed25_bcf5_39ec,
                0x7d13_d912_e06f_e434,
                0x27b2_ac1d_e957_4581,
                0x0061_590b_4441_871d,
            ],
        ),
        (
            "green",
            [
                0x5f92_24eb_2cfe_0b3e,
                0x820a_7587_863f_6e23,
                0xffbd_8c5b_d2ac_b35b,
                0xe4a0_910a_6e5b_29fb,
                0xa588_2bd1_bf38_7491,
                0x8af3_9456_6b47_c1ec,
                0x850f_e30f_db5d_c1a7,
                0xfe62_34d4_bdaf_e2ed,
                0x1f73_21a1_8a85_c327,
                0x892b_5506_9394_9a86,
                0xd140_f530_1bad_21a0,
                0xcfcd_ce53_9334_2fe5,
                0xc22f_364b_34f5_8fa5,
                0x2d7c_d7f9_f5d8_fe90,
                0x5be1_2cd5_c065_f528,
            ],
        ),
        (
            "blue",
            [
                0x3deb_853d_19c3_587f,
                0x0634_43c2_ff61_c5c2,
                0x1e9b_62a3_4589_ff0f,
                0x526c_264e_d52a_f0b5,
                0xb730_a94a_e473_8a83,
                0x5dc2_dd47_a157_4d4f,
                0xa6c8_5fa0_4cb5_72d9,
                0x46c6_a3c5_1d1e_579f,
                0xe264_dd58_7314_2927,
                0x2bdb_af2f_bb5a_5ee0,
                0x6333_8abb_b061_47a2,
                0x3c0b_e620_f709_1622,
                0x2359_785e_4306_44fd,
                0x94ff_b097_97d0_ca03,
                0xa04b_97be_2df8_b003,
            ],
        ),
        (
            "cyan",
            [
                0xd760_752c_446d_4cca,
                0xf1f9_f105_ef0e_aa28,
                0x713a_b1de_eb54_9335,
                0xb2df_eaac_ec89_e643,
                0x4b26_df89_0373_41e9,
                0x1647_1460_ba43_2b49,
                0x9e8e_83aa_6098_cff2,
                0x2f73_c57d_e05a_be6e,
                0x4567_0f52_02b0_c747,
                0x9ffe_048c_1771_39d9,
                0x6cc4_102a_3971_9a12,
                0x4e24_160d_3edb_a2ce,
                0x8e6c_323d_03da_5b3f,
                0xc1f2_135f_f38f_17ed,
                0x2e44_e273_67e3_bba2,
            ],
        ),
        (
            "purple",
            [
                0xddfa_b6a1_5da2_3ac7,
                0xd769_75b6_d751_f7ba,
                0xb30b_e436_758b_01c3,
                0xd3ef_070b_f271_ddd4,
                0x3202_bac0_846c_1e1e,
                0x6234_3b5d_2844_1753,
                0x18ba_d777_e034_913c,
                0xe9f4_9342_d3f7_c380,
                0x7caa_e0a8_b0fe_ab7b,
                0x54af_ef06_1433_9392,
                0xe118_2be5_9ede_5682,
                0x9289_a26e_2156_814d,
                0x4097_538b_f6b9_fd7a,
                0x8653_5359_7dc6_152d,
                0x5400_8808_7b0f_18ba,
            ],
        ),
        (
            "orange",
            [
                0xce92_9803_2194_06c9,
                0x52e6_e1e2_39c0_dc63,
                0x2c10_9915_f36f_99fb,
                0xf65a_ba15_7e6a_39ae,
                0x4cef_b0bb_103c_27dc,
                0x3858_609b_182f_d5a1,
                0x635d_c081_e89e_a724,
                0x541b_f7b7_a998_4407,
                0x69f9_493e_92dc_d4f1,
                0xce51_b1b1_487d_1064,
                0xce9c_fa89_eb82_cdb0,
                0xfd4a_d122_8743_7de4,
                0x5c20_70ea_c3df_f55e,
                0xf721_5980_9692_6fd0,
                0x604e_76fe_72c9_5d06,
            ],
        ),
        (
            "pink",
            [
                0x04e1_9689_fe87_d953,
                0x2532_a198_5ec4_e099,
                0xf89c_e254_e004_f3cc,
                0x9c14_235f_a957_038d,
                0xb8fa_2525_6dd9_9f99,
                0x1342_bc3d_b52a_cc60,
                0x5b7d_a0e1_0f85_1b44,
                0xa97f_ce3d_0c49_bc6a,
                0x2866_7e8f_397f_9bff,
                0xe2f4_dfdf_d0c8_3eb0,
                0xbd1c_0569_c60c_2a2f,
                0xd6ce_c7dc_c254_57da,
                0xd3c0_ee41_c2f2_6ddb,
                0x7616_bc7c_d655_719e,
                0x81c2_359c_af43_52fa,
            ],
        ),
        (
            "white",
            [
                0x7461_65a0_c995_6f36,
                0xa763_096f_f2a3_c500,
                0x5f82_1e78_c258_8eef,
                0xe92b_3ab6_f8f5_4595,
                0xc409_8f45_7472_de5e,
                0x91c4_3c08_531d_0b8d,
                0x9374_6a46_f513_4380,
                0xfd6b_b7a7_e644_c59a,
                0x1f45_c270_58b8_3319,
                0x9bc3_d276_7eb7_ed3e,
                0xf14c_5478_eabd_567a,
                0xd601_ec35_d262_6bcd,
                0x5409_c727_152d_5d79,
                0x1d7c_3217_181d_bd66,
                0x3b85_ad83_6684_d731,
            ],
        ),
        (
            "warm",
            [
                0x4aca_0281_02de_433e,
                0x0694_8bab_f5ff_9f1d,
                0x81db_21d6_78cc_f838,
                0x1fa5_8c1e_f635_987d,
                0x45ea_fe96_52fb_6f81,
                0xd34e_1f44_e52b_2ffa,
                0xabc3_8017_86ab_6845,
                0x977b_10eb_42f5_d893,
                0x8aac_2153_220a_0fbe,
                0xdd1e_6d57_a06d_5851,
                0x635b_6f60_0864_2964,
                0x6544_3675_55ac_4ea4,
                0x15df_fda7_79ed_6df5,
                0xa3d6_62ce_26f2_cf68,
                0x67d2_8b80_2d01_5220,
            ],
        ),
    ];

    /// The first builder's answer to Q1 on #8870, point 3: an app made for
    /// five levels must light the lamp exactly as before, each level at its
    /// old step (`Light::LEGACY_STEPS`) with the same brightness, never one
    /// level dimmer. For each of the ten colours at each level, the colour
    /// 16605 told the app is saved and previewed over any light now, and
    /// gives the very light 16605 kept (the same message, a level and no
    /// step or tint), told back as the same colour, and the ring draws it
    /// frame for frame as 16605 drew it, under three ceilings.
    #[test]
    fn an_old_apps_five_levels_light_the_lamp_exactly_as_on_16605() {
        let befores = [
            first(),
            light(true, "blue", 3),
            stepped("blue", 3),
            stepped("mint", 8),
            light(false, "red", 4),
        ];
        assert_eq!(RING_16605.map(|(colour, _)| colour), Light::COLOURS);
        for (colour, digests) in RING_16605 {
            for level in 1..=Light::BRIGHTEST {
                let sent = rgb_16605(colour, level);
                assert_eq!(level_16605(sent), level, "{colour} {level}");
                let kept_16605 = Light::new(true, colour, level).unwrap();
                for before in &befores {
                    // The one colour that is not a choice: the one the app
                    // was told for the light now, sent back, which keeps it
                    // (a page saving what it read); for a light at one of
                    // the five levels that is that same level.
                    let wanted = if rgb(before) == sent {
                        before
                    } else {
                        &kept_16605
                    };
                    let saved = chosen(&custom(sent), Some(before)).unwrap();
                    assert_eq!(&saved, wanted, "{colour} {level} over {before:?}");
                    let shown = previewed(&json!({"color": sent}), Some(before)).unwrap();
                    assert_eq!(&shown, wanted, "{colour} {level} over {before:?}");
                }
                assert_eq!(rgb(&kept_16605), sent, "{colour} {level}");
                assert_eq!(
                    kept_16605.step_now(),
                    Light::LEGACY_STEPS[usize::from(level) - 1]
                );
                let lit = lamp_voice::ring_face::Lit::from_light(&kept_16605).unwrap();
                let at = usize::from(level - 1) * 3;
                for (ceiling, digest) in [24, 48, 255].into_iter().zip(&digests[at..at + 3]) {
                    assert_eq!(
                        ring_digest(lit, ceiling),
                        *digest,
                        "{colour} level {level} under {ceiling}"
                    );
                }
            }
        }
        // Any colour an old app sends is the level 16605 read it at, whatever
        // its hue: a mid amber is level 3, step 7, not a level dimmer.
        for sent in [
            [128, 70, 0],
            [20, 0, 10],
            [0, 0, 200],
            [1, 0, 0],
            [30, 200, 90],
        ] {
            let saved = chosen(&custom(sent), None).unwrap();
            assert_eq!(saved.level, level_16605(sent), "{sent:?}");
            assert_eq!(saved.step, None, "{sent:?}");
        }
        assert_eq!(chosen(&custom([128, 70, 0]), None).unwrap().step_now(), 7);
    }

    /// An app with ten steps says `level` beside its colour: that step, the
    /// colour its hue alone. A `level` outside 1 to 10 is refused.
    #[test]
    fn an_app_with_ten_steps_sends_a_level_beside_its_colour() {
        let data = json!({"mode": "custom", "color": [255, 140, 0], "level": 3});
        assert_eq!(chosen(&data, None), Ok(stepped("warm", 3)));
        assert_eq!(previewed(&data, None), Ok(stepped("warm", 3)));
        let own = chosen(
            &json!({"mode": "custom", "color": [30, 200, 90], "level": 6}),
            None,
        )
        .unwrap();
        assert_eq!((own.tint, own.step), (Some([38, 255, 115]), Some(6)));
        // Black is off, a level or not.
        let off = chosen(
            &json!({"mode": "custom", "color": [0, 0, 0], "level": 3}),
            None,
        );
        assert_eq!(off.map(|light| light.on), Ok(false));
        for level in [json!(0), json!(11), json!(2.5), json!("3")] {
            let data = json!({"mode": "custom", "color": [255, 0, 0], "level": level});
            assert_eq!(
                chosen(&data, None),
                Err("level must be a whole number from 1 to 10".to_owned()),
                "{level}"
            );
        }
    }

    /// The Reviewer-lead's P3 on #8870: the default is judged by the step
    /// shown, not how it was written. The app's own default colour sent
    /// back, the light the lamp starts with at its step, and the voice's
    /// dimmer then brighter, are all still `default`, in `led.resting.get`
    /// and in `led.faces.get`; a step brighter, another colour or the light
    /// off are not.
    #[test]
    fn the_default_is_judged_by_the_step_shown_not_how_it_was_written() {
        let sent_back = chosen(&custom(rgb(&first())), None).unwrap();
        assert_eq!(rgb(&first()), [51, 28, 0]);
        assert_eq!(sent_back, first());
        let moved_back = first().at_step(1).at_step(2);
        for light in [first(), first().at_step(2), sent_back, moved_back] {
            assert_eq!(snapshot(&light)["mode"], "default", "{light:?}");
            assert_eq!(snapshot(&light)["color"], Value::Null, "{light:?}");
            let faces = faces_snapshot(&light, &LightFaces::default());
            assert_eq!(faces["faces"]["resting"]["default"], true, "{light:?}");
        }
        for light in [
            first().at_step(3),
            stepped("blue", 2),
            Light {
                on: false,
                ..first()
            },
        ] {
            assert_ne!(snapshot(&light)["mode"], "default", "{light:?}");
            let faces = faces_snapshot(&light, &LightFaces::default());
            assert_eq!(faces["faces"]["resting"]["default"], false, "{light:?}");
        }
    }

    /// The colour chosen is kept: an app's colour that is no named one is
    /// the light's own tint, scaled to its brightest channel, never snapped
    /// to the nearest of the ten.
    #[test]
    fn a_colour_the_app_sends_is_kept_as_it_is_not_snapped() {
        let own = nearest([30, 200, 90]).unwrap();
        assert_eq!(own.tint, Some([38, 255, 115]));
        assert_eq!((own.level, own.step), (4, None));
        assert!(own.check().is_ok());
        // Told back at its level, as 16605 would tell it, and saved again
        // unchanged.
        assert_eq!(rgb(&own), [30, 204, 92]);
        assert_eq!(chosen(&custom(rgb(&own)), Some(&own)), Ok(own.clone()));
        // Two colours the old ten would both call green are two lights.
        let other = nearest([60, 200, 20]).unwrap();
        assert_ne!(other.tint, own.tint);
        // A dim amber of the app's own is its own too: V1's example.
        let dim = nearest([8, 4, 1]).unwrap();
        assert_eq!(dim.tint, Some([255, 128, 32]));
        assert_eq!(dim.level, 1);
        // A named colour at any brightness is that name, with no tint.
        assert_eq!(nearest([51, 28, 0]), Some(light(true, "warm", 1)));
        assert_eq!(nearest([255, 0, 0]), Some(light(true, "red", 5)));
        assert_eq!(
            nearest([255, 255, 255]).map(|light| light.colour),
            Some("white".into())
        );
        assert_eq!(nearest([255, 173, 148]), Some(light(true, "peach", 5)));
        // The faintest colour is the lowest level, not off; black is off.
        assert_eq!(nearest([1, 0, 0]), Some(light(true, "red", 1)));
        assert_eq!(nearest([0, 0, 0]), None);
        assert_eq!(rgb(&light(false, "red", 5)), [0, 0, 0]);
        assert_eq!(rgb(&light(true, "red", 5)), [255, 0, 0]);
        // A step of the ten is told at the level at or under it.
        assert_eq!(rgb(&stepped("red", 4)), [51, 0, 0]);
        assert_eq!(rgb(&stepped("red", 1)), [51, 0, 0]);
    }

    #[test]
    fn the_snapshot_is_v1s_shape_with_the_light_by_its_own_names_and_what_it_takes() {
        assert_eq!(
            snapshot(&first()),
            json!({
                "mode": "default",
                "color": null,
                "default": {"effect": "breathing", "color": [51, 28, 0]},
                "effective": {"effect": "breathing", "color": [51, 28, 0]},
                "light": {"on": true, "colour": "warm", "level": 1},
                "name": "warm",
                "colours": "any",
                "levels": 10,
            })
        );
        // Told as 16605 told it: blue at level 3 is 3/5 of 255.
        let blue = snapshot(&light(true, "blue", 3));
        assert_eq!(blue["mode"], "custom");
        assert_eq!(blue["color"], json!([0, 34, 153]));
        assert_eq!(blue["effective"]["color"], json!([0, 34, 153]));
        assert_eq!(blue["name"], "blue");
        let off = snapshot(&light(false, "blue", 3));
        assert_eq!(off["mode"], "off");
        assert_eq!(off["color"], Value::Null);
        assert_eq!(
            off["effective"],
            json!({"effect": "solid", "color": [0, 0, 0]})
        );
        assert_eq!(off["light"]["colour"], "blue");
        // A colour of its own is told as it is, with its nearest name in
        // the light and none as its own.
        let own = snapshot(&nearest([30, 200, 90]).unwrap());
        assert_eq!(own["color"], json!([30, 204, 92]));
        assert_eq!(own["light"]["tint"], json!([38, 255, 115]));
        assert_eq!(own["light"]["level"], 4);
        assert_eq!(own["name"], Value::Null);
        // One that is exactly a named colour is named, and a soft one too.
        assert_eq!(
            snapshot(&nearest([255, 173, 148]).unwrap())["name"],
            "peach"
        );
    }

    #[test]
    fn a_choice_is_checked_as_v1_checks_it_and_off_keeps_the_colour() {
        let now = light(true, "blue", 3);
        assert_eq!(chosen(&json!({"mode": "default"}), Some(&now)), Ok(first()));
        assert_eq!(
            chosen(&json!({"mode": "off"}), Some(&now)),
            Ok(light(false, "blue", 3))
        );
        assert_eq!(
            chosen(&json!({"mode": "off"}), None),
            Ok(light(false, "warm", 1))
        );
        assert_eq!(
            chosen(&json!({"mode": "custom", "color": [255, 0, 0]}), Some(&now)),
            Ok(light(true, "red", 5))
        );
        assert_eq!(
            chosen(&json!({"mode": "custom", "color": [0, 0, 0]}), Some(&now)),
            Ok(light(false, "blue", 3))
        );
        let own = chosen(&json!({"mode": "custom", "color": [30, 200, 90]}), None).unwrap();
        assert_eq!(own.tint, Some([38, 255, 115]));
        for (data, why) in [
            (json!({"mode": "custom"}), "color must be [r, g, b]"),
            (
                json!({"mode": "custom", "color": [1, 2]}),
                "color must be [r, g, b]",
            ),
            (
                json!({"mode": "custom", "color": [1, 2, 256]}),
                "color channels must be 0-255",
            ),
            (
                json!({"mode": "custom", "color": [1, -2, 3]}),
                "color channels must be 0-255",
            ),
            (
                json!({"mode": "bright"}),
                "mode must be default, off or custom (got \"bright\")",
            ),
            (json!({}), "mode must be default, off or custom (got \"\")"),
        ] {
            assert_eq!(chosen(&data, Some(&now)), Err(why.to_owned()), "{data}");
        }
        let pink = previewed(&json!({"color": [20, 0, 10]}), Some(&now)).unwrap();
        assert_eq!(pink.tint, Some([255, 0, 128]));
        assert_eq!((pink.level, pink.step), (1, None));
        assert_eq!(
            previewed(&json!({"color": [0, 0, 0]}), Some(&now)),
            Ok(light(false, "blue", 3))
        );
        assert!(previewed(&json!({"color": "red"}), Some(&now)).is_err());
    }

    /// `led.faces.get`: every face as a colour and a level, the lamp's own
    /// ones flagged `default`, with what the lamp takes.
    #[test]
    fn the_faces_snapshot_tells_each_face_and_what_the_lamp_takes() {
        let got = faces_snapshot(&first(), &LightFaces::default());
        assert_eq!(got["colours"], "any");
        assert_eq!(got["levels"], 10);
        let faces = &got["faces"];
        assert_eq!(
            faces["resting"],
            json!({"color": [255, 140, 0], "level": 2, "on": true, "default": true})
        );
        assert_eq!(
            faces["listening"],
            json!({"color": [128, 217, 255], "level": 10, "default": true})
        );
        assert_eq!(faces["thinking"]["color"], json!([255, 133, 10]));
        assert_eq!(faces["speaking"]["color"], json!([255, 184, 77]));
        // A face the person set is told as set; the others stay the lamp's.
        let set = LightFaces {
            speaking: Some(FaceLook {
                tint: [0, 255, 0],
                level: 4,
            }),
            ..LightFaces::default()
        };
        let got = faces_snapshot(&stepped("mint", 6), &set);
        assert_eq!(
            got["faces"]["speaking"],
            json!({"color": [0, 255, 0], "level": 4, "default": false})
        );
        assert_eq!(got["faces"]["listening"]["default"], true);
        assert_eq!(
            got["faces"]["resting"],
            json!({"color": [153, 255, 199], "level": 6, "on": true, "default": false})
        );
        assert_eq!(
            faces_snapshot(&light(false, "warm", 1), &set)["faces"]["resting"]["on"],
            false
        );
    }

    /// `led.faces.set`: the faces named change, the others stay, `default`
    /// gives a face back, resting is the person's light; bad input is refused.
    #[test]
    fn a_faces_choice_changes_only_the_faces_named_and_is_checked() {
        let before = LightFaces {
            thinking: Some(FaceLook {
                tint: [255, 0, 0],
                level: 3,
            }),
            ..LightFaces::default()
        };
        let (light, faces) = faces_chosen(
            &json!({"listening": {"color": [10, 20, 40], "level": 7}, "thinking": "default"}),
            before,
        )
        .unwrap();
        assert_eq!(light, None);
        assert_eq!(
            faces,
            LightFaces {
                listening: Some(FaceLook {
                    tint: [64, 128, 255],
                    level: 7
                }),
                ..LightFaces::default()
            }
        );
        let (light, faces) = faces_chosen(
            &json!({"resting": {"color": [255, 140, 0], "level": 4}}),
            before,
        )
        .unwrap();
        assert_eq!(light, Some(stepped("warm", 4)));
        assert_eq!(faces, before);
        let (light, _) = faces_chosen(&json!({"resting": "default"}), before).unwrap();
        assert_eq!(light, Some(first()));
        for (data, why) in [
            (json!({}), "led.faces.set takes"),
            (json!(null), "led.faces.set takes"),
            (json!({"offline": "default"}), "is not a face"),
            (json!({"speaking": "dim"}), "speaking:"),
            (json!({"speaking": {"color": [1, 2, 3]}}), "level must be"),
            (
                json!({"speaking": {"color": [1, 2, 3], "level": 0}}),
                "level must be",
            ),
            (
                json!({"speaking": {"color": [1, 2, 3], "level": 11}}),
                "level must be",
            ),
            (
                json!({"speaking": {"color": [1, 2], "level": 3}}),
                "color must be",
            ),
            (
                json!({"speaking": {"color": [0, 0, 0], "level": 3}}),
                "not black",
            ),
        ] {
            let why_not = faces_chosen(&data, before).unwrap_err();
            assert!(why_not.contains(why), "{data}: {why_not}");
        }
    }
}
