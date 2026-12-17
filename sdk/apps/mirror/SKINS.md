# Make a skin for Mirror

Click the robot, its name or ☰ → Customize. In **Customize**, pick a
**Colour**, then a **Finish**, or a **Pattern** (a skin). A colour and a pattern
replace each other; the finish stays and works on either, or on the factory
colour. Choose **Original** to restore the factory look. The display name,
colour, finish and pattern stay in this browser for this site and robot
profile. Clearing the name restores the profile name. **Match ring to colour**
uses the colour, or a pattern's second palette color, on robots with a ring.
Live brightness and power still apply. Original restores live color.
The wake word and physical robot stay unchanged.

## Share a finish

Copy [Terrazzo](src/customize/skins/terrazzo.json) into the same directory as
`tideline.json`. Try this ocean palette and a satin finish.

```json
{
  "id": "tideline", "name": "Tideline", "pattern": "stripes",
  "colors": ["#102b48", "#126078", "#20ada8", "#b0f3da", "#ffefcc"],
  "metalness": 0.08, "roughness": 0.35, "seed": 42
}
```

Run `npm ci` once in `sdk/apps/mirror`, then `npm test` and `npm run dev`.
Select **Tideline** and orbit the robot to see how the bands sit on its shell.
Share just the JSON file. A recipient adds it to `src/customize/skins/` and
rebuilds Mirror with `npm run build`. There is no external texture download.

- Give each file a unique, stable `id` using lowercase letters, digits and
  hyphens. The browser remembers that ID. `original` is reserved.
- Keep the visible `name` short (up to 24 characters).
- Choose `chips`, `brushed`, `grain`, `veins`, `stripes`, `pixel`, `spray`,
  `stars`, `foil`, `petals`, `weave` or `waves`. Supply three to eight six-digit hex colors.
  The first is the ground and the rest are accents.
- Set `metalness` and `roughness` between 0 and 1. Lower roughness gives
  sharper highlights. An integer `seed` makes randomized details repeatable.

## Colours and finishes

The colours and finishes are in [finishes.ts](src/customize/finishes.ts). A
finish is a set of physical material settings (three.js `MeshPhysicalMaterial`):

| Finish | What makes it |
|---|---|
| Matte | very rough, weak reflection |
| Satin | half rough with a thin, soft clear coat |
| Gloss | smooth paint under a mirror-like clear coat |
| Metallic | metal with tiny flakes under a clear coat |
| Chrome | fully metal and polished; the colour is lightened into a tint |
| Pearl | a clear coat with a thin-film shimmer (iridescence) and a soft sheen |
| Frosted | a soft sheen and a hazy coat; the robot's light glows through three times as bright |
| Soft-touch | almost no reflection and a velvet sheen, like rubbery plastic |

Mirror paints a physical copy of each shell material and leaves the original
untouched, so the ring's glow on the shell stays live.

## Add a robot

The profile supplies the model and a list of paintable material names in
`skinSlots.shell`. Use distinct materials for the shell and functional
parts such as lenses and diffusers. Mirror projects one 125 mm tile across
the model in its original pose, so no UV unwrap is required. Keep the model
in metres. Room objects never enter this selection.
