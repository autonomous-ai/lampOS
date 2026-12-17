// The living room in the evening: the robot on a side table at the end of a low sofa, a coffee table
// with popcorn, a lounge chair, a plant, a door intercom, dusk through the window and the TV's flickering glow
// across the room. Metres, side table top at y = 0, floor at -0.55.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, pack, part, place, release, surface } from './kit.ts';
import { FONT, canvasTexture, tiled } from './office-kit.ts';
import { runWatcher } from './runs.ts';

const FLOOR = -0.55;
const CEILING = 2.15;
const WALL = -0.75;

/** Dusk over rooftops: a warm horizon under a deepening sky. */
function dusk() {
  return canvasTexture(768, 1024, ctx => {
    const sky = ctx.createLinearGradient(0, 0, 0, 1024);
    sky.addColorStop(0, '#2e3f6e');
    sky.addColorStop(0.55, '#c9787a');
    sky.addColorStop(0.8, '#f2b07a');
    sky.addColorStop(1, '#f7d39a');
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 768, 1024);
    let s = 9;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    ctx.fillStyle = '#3a2f3f';
    for (let x = -20; x < 800;) {
      const w = 60 + rand() * 80, h = 90 + rand() * 120;
      ctx.beginPath();
      ctx.moveTo(x, 1024);
      ctx.lineTo(x, 1024 - h);
      ctx.lineTo(x + w / 2, 1024 - h - 40 - rand() * 30);
      ctx.lineTo(x + w, 1024 - h);
      ctx.lineTo(x + w, 1024);
      ctx.fill();
      ctx.fillStyle = 'rgba(255,205,130,0.9)';
      for (let i = 0; i < 2; i++) if (rand() > 0.4) ctx.fillRect(x + 12 + rand() * (w - 30), 1024 - h + 20 + rand() * (h - 50), 10, 12);
      ctx.fillStyle = '#3a2f3f';
      x += w + 4;
    }
  });
}

/** A still from the film on the TV: a night street in teal and amber. */
function film() {
  return canvasTexture(1024, 576, ctx => {
    const g = ctx.createLinearGradient(0, 0, 0, 576);
    g.addColorStop(0, '#0d2430');
    g.addColorStop(1, '#173c46');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 1024, 576);
    ctx.fillStyle = '#081820';
    for (let i = 0; i < 8; i++) ctx.fillRect(i * 140 - 20, 200 + (i % 3) * 40, 110, 400);
    const glow = ctx.createRadialGradient(640, 260, 10, 640, 260, 220);
    glow.addColorStop(0, 'rgba(255,190,110,0.9)');
    glow.addColorStop(1, 'rgba(255,190,110,0)');
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, 1024, 576);
    ctx.font = `600 34px ${FONT}`;
    ctx.fillStyle = 'rgba(244,239,230,0.85)';
    ctx.textAlign = 'center';
    ctx.fillText('THE LONG NIGHT', 512, 520);
  });
}

/** The TV's menu and the film's end credits. */
function tvCard(title: string, sub: string, dark: string) {
  return canvasTexture(1024, 576, ctx => {
    ctx.fillStyle = dark;
    ctx.fillRect(0, 0, 1024, 576);
    ctx.textAlign = 'center';
    ctx.font = `600 54px ${FONT}`;
    ctx.fillStyle = 'rgba(244,239,230,0.92)';
    ctx.fillText(title, 512, 270);
    ctx.font = `400 28px ${FONT}`;
    ctx.fillStyle = 'rgba(196,187,173,0.9)';
    ctx.fillText(sub, 512, 330);
  });
}

/** A low-pile rug with a geometric pattern. */
function rug() {
  return canvasTexture(1024, 768, ctx => {
    ctx.fillStyle = '#c9b49a';
    ctx.fillRect(0, 0, 1024, 768);
    ctx.strokeStyle = '#8a5a44';
    ctx.lineWidth = 10;
    for (let x = 60; x < 1000; x += 120) {
      ctx.beginPath();
      ctx.moveTo(x, 60);
      ctx.lineTo(x + 60, 384);
      ctx.lineTo(x, 708);
      ctx.stroke();
    }
    ctx.strokeStyle = '#4f5d75';
    ctx.lineWidth = 22;
    ctx.strokeRect(24, 24, 976, 720);
  });
}

/** A framed abstract print in the room's warm colours. */
// The door intercom on the wall behind the robot: dark until the doorbell rings, then the
// doorbell camera's picture and what it sees (home/doorbell), for any robot in the room.
function intercom() {
  const canvas = document.createElement('canvas');
  canvas.width = 512;
  canvas.height = 384;
  const ctx = canvas.getContext('2d')!;
  const texture = new T.CanvasTexture(canvas);
  texture.colorSpace = T.SRGBColorSpace;
  texture.anisotropy = 8;
  const draw = (seen?: string, known?: string) => {
    ctx.fillStyle = '#07090b';
    ctx.fillRect(0, 0, 512, 384);
    if (!seen) {
      // Standby: a door, and the doorbell camera's ready light.
      const glow = ctx.createLinearGradient(0, 0, 0, 384);
      glow.addColorStop(0, '#16202a');
      glow.addColorStop(1, '#0b1016');
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, 512, 384);
      ctx.strokeStyle = '#6f8396';
      ctx.lineWidth = 8;
      ctx.strokeRect(216, 92, 80, 136);
      ctx.fillStyle = '#6f8396';
      ctx.beginPath();
      ctx.arc(278, 164, 7, 0, Math.PI * 2);
      ctx.fill();
      ctx.font = `600 30px ${FONT}`;
      ctx.textAlign = 'center';
      ctx.fillStyle = '#9fb0c0';
      ctx.fillText('Front door', 256, 286);
      ctx.font = `400 20px ${FONT}`;
      ctx.fillStyle = '#6f8396';
      ctx.fillText('camera ready', 266, 322);
      ctx.textAlign = 'left';
      ctx.fillStyle = '#5ccf8a';
      ctx.beginPath();
      ctx.arc(194, 315, 7, 0, Math.PI * 2);
      ctx.fill();
      texture.needsUpdate = true;
      return;
    }
    // The doorstep: a porch light, the door frame, and whoever stands there.
    const porch = ctx.createRadialGradient(256, 40, 10, 256, 120, 300);
    porch.addColorStop(0, '#6b5a40');
    porch.addColorStop(1, '#141a20');
    ctx.fillStyle = porch;
    ctx.fillRect(0, 0, 512, 384);
    ctx.fillStyle = '#20262c';
    ctx.fillRect(96, 30, 320, 260);
    ctx.fillStyle = '#323a42';
    ctx.fillRect(116, 46, 280, 244);
    ctx.fillStyle = known ? '#c98a3c' : '#3f6fa8';
    ctx.beginPath();
    ctx.arc(256, 128, 40, 0, Math.PI * 2);
    ctx.fill();
    ctx.beginPath();
    ctx.ellipse(256, 270, 92, 104, 0, Math.PI, 0);
    ctx.fill();
    // The caption band.
    ctx.fillStyle = 'rgba(6,8,10,0.86)';
    ctx.fillRect(0, 262, 512, 122);
    ctx.fillStyle = '#e9b44c';
    ctx.beginPath();
    ctx.arc(36, 296, 9, 0, Math.PI * 2);
    ctx.fill();
    ctx.font = `700 28px ${FONT}`;
    ctx.fillStyle = '#f3f1ec';
    ctx.fillText(known ? `${known} is at the door` : 'Someone at the door', 58, 306, 430);
    ctx.font = `400 21px ${FONT}`;
    ctx.fillStyle = '#b9c0c7';
    let line = '';
    let y = 342;
    for (const word of seen.split(' ')) {
      if (ctx.measureText(line + word).width > 456 && line) {
        ctx.fillText(line, 28, y);
        y += 26;
        line = '';
      }
      line += word + ' ';
    }
    ctx.fillText(line, 28, y);
    texture.needsUpdate = true;
  };
  draw();
  return { texture, draw };
}

function abstract() {
  return canvasTexture(512, 640, ctx => {
    ctx.fillStyle = '#efe6d6';
    ctx.fillRect(0, 0, 512, 640);
    ctx.fillStyle = '#c0613d';
    ctx.beginPath();
    ctx.arc(200, 260, 130, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#2f4858';
    ctx.fillRect(250, 300, 190, 240);
    ctx.fillStyle = '#e9c46a';
    ctx.fillRect(90, 430, 140, 30);
  });
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'living-room';
  const props = await pack(ctx, 'rooms/living-room.glb');

  const planks = tiled('planks', [4, 4], { color: '#a98463', roughness: 0.5, normal: 0.5 });
  const wall = tiled('plaster', [5, 2], { color: '#d8cab6', roughness: 0.92, normal: 0.4 });
  const accent = tiled('plaster', [3, 2], { color: '#46604f', roughness: 0.9, normal: 0.4 });

  // Shell: oak floor, a deep green wall behind the sofa, warm plaster around, a ceiling.
  const floor = part(root, new T.PlaneGeometry(10, 9), planks, 0.5, FLOOR, 1);
  floor.rotation.x = -Math.PI / 2;
  floor.castShadow = false;
  const ceiling = part(root, new T.PlaneGeometry(10, 9), surface('#efe9e0', 0.95), 0.5, CEILING, 1);
  ceiling.rotation.x = Math.PI / 2;
  ceiling.castShadow = false;
  box(root, accent, 10, CEILING - FLOOR, 0.1, 0.5, (CEILING + FLOOR) / 2, WALL - 0.05).castShadow = false;
  box(root, wall, 0.1, CEILING - FLOOR, 9, -1.75, (CEILING + FLOOR) / 2, 1).castShadow = false;
  box(root, wall, 0.1, CEILING - FLOOR, 9, 3.6, (CEILING + FLOOR) / 2, 1).castShadow = false;

  // The side table with the robot, a framed photo and a small bowl; the sofa beside it.
  place(props, root, 'side_table_01', -0.4, FLOOR, -0.08, 1, 0);
  place(props, root, 'standing_picture_frame_02', -0.58, 0, -0.22, 0.85, 0.5);
  // A low modern sofa right beside the side table: its seat and cushions stay in the default view.
  place(props, root, 'sofa_02', 0.84, FLOOR, -0.33, 1, 0);
  place(props, root, 'throw_pillows_01', 1.15, FLOOR + 0.4, -0.5, 0.7, 0.1);
  // The TV remote, lost between the sofa cushions on the left (Where's the remote?).
  const remote = new T.Group();
  remote.position.set(0.3, FLOOR + 0.4, -0.2);
  remote.rotation.set(0.12, 0.5, 0.05);
  box(remote, surface('#1b1c1f', 0.5), 0.05, 0.022, 0.18, 0, 0.011, 0, 0.008);
  for (let i = 0; i < 6; i++) box(remote, surface(i ? '#55585e' : '#c0392b', 0.4), 0.012, 0.005, 0.012, (i % 2 ? 0.01 : -0.01), 0.024, -0.05 + Math.floor(i / 2) * 0.025, 0.002);
  root.add(remote);

  // The coffee table with a bowl of popcorn; a lounge chair; a plant; a rug.
  place(props, root, 'modern_coffee_table_02', 1.25, FLOOR, 1.15, 0.85, 0.2);
  const tableTop = FLOOR + 0.369 * 0.85;
  const bowl = place(props, root, 'wooden_bowl_02', 1.1, tableTop, 1.1, 1.6, 0);
  if (bowl) {
    const corn = new T.MeshPhysicalMaterial({ color: '#f6ecd0', roughness: 0.9 });
    const geo = new T.IcosahedronGeometry(0.011, 0);
    let s = 4;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (let i = 0; i < 45; i++) {
      const a = rand() * Math.PI * 2, r = Math.sqrt(rand()) * 0.075;
      const kernel = part(root, geo, corn, 1.1 + Math.cos(a) * r, tableTop + 0.07 + rand() * 0.04 - r * 0.25, 1.1 + Math.sin(a) * r);
      kernel.scale.set(1 + rand() * 0.5, 0.8 + rand() * 0.4, 1 + rand() * 0.4);
      kernel.castShadow = false;
    }
  }
  place(props, root, 'mid_century_lounge_chair', -1.0, FLOOR, 1.15, 0.85, 0.75);
  place(props, root, 'potted_plant_02', 2.3, FLOOR, -0.42, 1.4, 0.4);
  const carpet = part(root, new T.PlaneGeometry(2.6, 1.9), new T.MeshPhysicalMaterial({ map: rug(), roughness: 1, sheen: 0.5 }), 1.2, FLOOR + 0.004, 1.1);
  carpet.rotation.x = -Math.PI / 2;
  carpet.castShadow = false;

  // Over the sofa, a framed print; the window on the left wall at dusk.
  const art = part(root, new T.PlaneGeometry(0.62, 0.78), new T.MeshPhysicalMaterial({ map: abstract(), roughness: 0.7 }), 0.84, 1.0, WALL + 0.012);
  art.castShadow = false;
  box(root, surface('#2a2522', 0.5), 0.68, 0.84, 0.025, 0.84, 1.0, WALL + 0.002);
  const door = intercom();
  const doorScreen = new T.MeshPhysicalMaterial({ color: '#05070a', roughness: 0.2, clearcoat: 1, emissive: 0xffffff, emissiveMap: door.texture, emissiveIntensity: 0.25 });
  // A slim plastic case with the screen at the top and the call button below it.
  box(root, surface('#d6d2ca', 0.4), 0.2, 0.2, 0.022, -0.2, 0.3, WALL + 0.012);
  part(root, new T.PlaneGeometry(0.18, 0.135), doorScreen, -0.2, 0.32, WALL + 0.024).castShadow = false;
  const call = part(root, new T.CylinderGeometry(0.013, 0.013, 0.008, 24), surface('#3a3f45', 0.5, 0.3), -0.2, 0.226, WALL + 0.026);
  call.rotation.x = Math.PI / 2;
  const wz = 0.75, ww = 1.2, wy = 0.95, wh = 1.45;
  const view = new T.MeshBasicMaterial({ map: dusk(), color: new T.Color(ctx.hdr ? 1.3 : 1, ctx.hdr ? 1.25 : 0.95, ctx.hdr ? 1.2 : 0.9) });
  const pane = part(root, new T.PlaneGeometry(ww, wh), view, -1.696, wy, wz);
  pane.rotation.y = Math.PI / 2;
  pane.castShadow = pane.receiveShadow = false;
  const frame = surface('#f0ebe2', 0.5);
  for (const dz of [-ww / 2, 0, ww / 2]) box(root, frame, 0.06, wh + 0.05, 0.045, -1.685, wy, wz + dz);
  for (const dy of [-wh / 2, wh / 2]) box(root, frame, 0.06, 0.045, ww + 0.05, -1.685, wy + dy, wz);

  // The TV across the room, on a low walnut unit, showing the film.
  const media = new T.Group();
  media.position.set(1.0, FLOOR, 3.1);
  media.rotation.y = Math.PI;
  box(media, surface('#4a3426', 0.55), 1.9, 0.45, 0.42, 0, 0.225, 0, 0.01);
  box(media, surface('#0c0d0f', 0.35), 1.42, 0.82, 0.04, 0, 0.98, 0.05, 0.006);
  const shows = { menu: tvCard('The Long Night', '▶ Play · 1 h 52 min', '#141b26'), playing: film(), ended: tvCard('THE END', 'Thanks for watching', '#07090c') };
  const screen = new T.MeshPhysicalMaterial({ color: '#03050a', roughness: 0.15, emissive: 0xffffff, emissiveMap: shows.playing, emissiveIntensity: ctx.hdr ? 1.3 : 0.8 });
  const tv = part(media, new T.PlaneGeometry(1.38, 0.78), screen, 0, 0.98, 0.071);
  tv.castShadow = false;
  root.add(media);

  // Light: dusk through the window is the key; a warm floor lamp in the corner; the TV's cool,
  // slowly flickering glow on the sofa and the person sitting on it.
  const tvGlow = new T.PointLight('#7fb6d6', ctx.hdr ? 1.6 : 1.1, 6, 1.4);
  tvGlow.position.set(1.0, 0.45, 2.8);
  const lampGlow = new T.PointLight('#ffc98a', ctx.hdr ? 3.2 : 2.2, 5, 1.6);
  lampGlow.position.set(3.1, 1.2, 0.6);
  const stand = new T.Group();
  stand.position.set(3.15, FLOOR, 0.6);
  part(stand, new T.CylinderGeometry(0.14, 0.16, 0.02, 32), surface('#1e1e20', 0.4, 0.6), 0, 0.01, 0);
  part(stand, new T.CylinderGeometry(0.012, 0.012, 1.55, 12), surface('#1e1e20', 0.4, 0.6), 0, 0.78, 0);
  const shade = part(stand, new T.CylinderGeometry(0.16, 0.22, 0.3, 32, 1, true),
    new T.MeshPhysicalMaterial({ color: '#f3e6cf', roughness: 0.9, emissive: new T.Color('#ffd9a0'), emissiveIntensity: ctx.hdr ? 0.9 : 0.5, side: T.DoubleSide }), 0, 1.6, 0);
  shade.castShadow = false;
  footprint(stand, 0.28, 0.28, true, 0.3);
  root.add(stand, tvGlow, lampGlow, new T.HemisphereLight('#f0d9c4', '#3a2a20', ctx.hdr ? 0.3 : 0.5));

  // Movie night: home/scene "movie" dims the floor lamp and the room; "normal" brings them back.
  const hemi = root.children.find(child => child instanceof T.HemisphereLight) as T.HemisphereLight;
  const bright = { lamp: lampGlow.intensity, shade: shade.material as T.MeshPhysicalMaterial, glow: (shade.material as T.MeshPhysicalMaterial).emissiveIntensity, hemi: hemi.intensity };
  let dim = 0, dimTarget = 0, playing = true, ringing = 0;
  const newRun = runWatcher();
  let envBase: number | undefined;
  const flicker = (t: number) => 0.75 + 0.25 * (0.5 * Math.sin(t * 2.3) + 0.3 * Math.sin(t * 5.1 + 1.3) + 0.2 * Math.sin(t * 11.7));
  return {
    root,
    sky: '#2a2230',
    exposure: 0.95,
    environment: { url: 'rooms/living-room.hdr', intensity: 0.25, rotation: 0.8 },
    // Dusk: low and orange, through the window on the left.
    sun: { color: '#ffc49a', intensity: 2.2, position: [-3.6, 1.3, 1.0], target: [0.4, -0.3, 0], angle: 0.32, penumbra: 0.6 },
    topics: ['home/scene', 'media/tv', 'home/doorbell', 'sim/stage'],
    onTopic(topic, message) {
      const m = message as { scene?: string; state?: string; seen?: string; known?: string; moment?: string };
      if (topic === 'home/doorbell' && m?.state === 'ringing' && typeof m.seen === 'string') {
        door.draw(m.seen, typeof m.known === 'string' ? m.known : undefined);
        ringing = 1;
      }
      // The intercom goes dark when another run starts.
      if (topic === 'sim/stage' && newRun(m)) {
        door.draw();
        ringing = 0;
      }
      if (topic === 'home/scene' && typeof m?.scene === 'string') dimTarget = m.scene === 'movie' ? 1 : 0;
      if (topic === 'media/tv' && (m?.state === 'menu' || m?.state === 'playing' || m?.state === 'ended')) {
        screen.emissiveMap = shows[m.state];
        playing = m.state === 'playing';
        if (m.state === 'menu') dimTarget = 0;
      }
    },
    update(t, dt) {
      const f = playing ? flicker(t) : 0.9;
      dim += (dimTarget - dim) * Math.min(1, dt * 1.5);
      const keep = 1 - 0.95 * dim;
      lampGlow.intensity = bright.lamp * keep;
      bright.shade.emissiveIntensity = bright.glow * keep;
      hemi.intensity = bright.hemi * (1 - 0.85 * dim);
      // The reflections dim with the room (the stage sets the base intensity when the room opens).
      if (dim > 0.001 || envBase !== undefined) {
        envBase ??= ctx.scene.environmentIntensity;
        ctx.scene.environmentIntensity = envBase * (1 - 0.7 * dim);
        if (dim <= 0.001) envBase = undefined;
      }
      tvGlow.intensity = (ctx.hdr ? 1.6 : 1.1) * f * (1 + 1.2 * dim);
      screen.emissiveIntensity = (ctx.hdr ? 1.3 : 0.8) * (0.85 + 0.15 * f);
      // Lit for 40 s after a ring, pulsing for the first 6; then the screen goes back to sleep.
      if (ringing > 0) {
        ringing = Math.max(0, ringing - dt / 40);
        if (ringing === 0) door.draw();
      }
      const pulse = ringing > 0.85 ? 0.25 * Math.max(0, Math.sin(t * 6)) : 0;
      doorScreen.emissiveIntensity = ringing > 0 ? (ctx.hdr ? 1.2 : 0.8) * (1 + pulse) : 0.25;
    },
    quality(level) {
      lampGlow.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}
