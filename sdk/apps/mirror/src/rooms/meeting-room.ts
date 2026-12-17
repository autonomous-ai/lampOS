// The meeting room: the robot on a long oak table, six chairs, a wall display with the agenda, a
// whiteboard, a glass wall onto the corridor and a linear pendant over the table that is the key
// light. Window light enters from the far left. Metres, table top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, pack, part, place, release, surface } from './kit.ts';
import { FONT, canvasTexture, mug, skyline, tiled } from './office-kit.ts';

const FLOOR = -0.73;
const CEILING = 1.95;
const TABLE = { w: 3.0, d: 1.2, x: 0.25, z: -0.42 };

function agenda(left?: number) {
  return canvasTexture(1280, 720, ctx => drawAgenda(ctx, left));
}

/** The agenda slide, with the meeting's time left in its corner once the calendar says it. */
function drawAgenda(ctx: CanvasRenderingContext2D, left?: number) {
  ctx.textAlign = 'left';
  {
    const bg = ctx.createLinearGradient(0, 0, 1280, 720);
    bg.addColorStop(0, '#16233a');
    bg.addColorStop(1, '#243b5a');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, 1280, 720);
    ctx.fillStyle = '#ffb547';
    ctx.fillRect(90, 110, 70, 8);
    ctx.font = `700 64px ${FONT}`;
    ctx.fillStyle = '#f4efe6';
    ctx.fillText('Spring planning', 90, 200);
    ctx.font = `400 34px ${FONT}`;
    ctx.fillStyle = '#c4cfdc';
    ['1  Where we are', '2  Roadmap for spring', '3  Hiring', '4  Next steps'].forEach((line, i) => ctx.fillText(line, 96, 300 + i * 64));
    ctx.fillStyle = 'rgba(255,255,255,0.08)';
    ctx.beginPath();
    ctx.arc(1010, 380, 190, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = '#7dd3fc';
    ctx.lineWidth = 18;
    ctx.beginPath();
    ctx.arc(1010, 380, 150, -Math.PI / 2, Math.PI * 0.9);
    ctx.stroke();
    ctx.font = `700 64px ${FONT}`;
    ctx.fillStyle = '#f4efe6';
    ctx.textAlign = 'center';
    ctx.fillText('72%', 1010, 400);
  }
  if (left === undefined) return;
  const minutes = Math.max(0, Math.ceil(left / 60));
  const colour = left <= 0 ? '#ff6b6b' : left <= 300 ? '#ffd166' : '#7ee2a8';
  ctx.textAlign = 'right';
  ctx.fillStyle = 'rgba(0,0,0,0.35)';
  ctx.beginPath();
  // Bottom right: the part of the screen the default view always shows.
  ctx.roundRect(900, 584, 340, 96, 20);
  ctx.fill();
  ctx.font = `700 54px ${FONT}`;
  ctx.fillStyle = colour;
  ctx.fillText(left <= 0 ? 'Time' : `${minutes} min left`, 1210, 652);
  ctx.textAlign = 'left';
}

function whiteboard() {
  return canvasTexture(1024, 640, ctx => {
    ctx.fillStyle = '#fbfcfc';
    ctx.fillRect(0, 0, 1024, 640);
    ctx.lineCap = 'round';
    ctx.lineWidth = 6;
    const pen = (colour: string, path: [number, number][]) => {
      ctx.strokeStyle = colour;
      ctx.beginPath();
      path.forEach(([x, y], i) => i ? ctx.lineTo(x, y) : ctx.moveTo(x, y));
      ctx.stroke();
    };
    ctx.font = `italic 600 44px "Marker Felt", "Comic Sans MS", ${FONT}`;
    ctx.fillStyle = '#1f4e9a';
    ctx.fillText('Pitch: 3 points', 60, 90);
    ctx.font = `italic 34px "Marker Felt", "Comic Sans MS", ${FONT}`;
    ctx.fillStyle = '#2b2f36';
    ['1. The pain: broken builds', '2. Twice as fast', '3. 199 $ · 5 min setup'].forEach((t, i) => ctx.fillText(t, 80, 170 + i * 60));
    pen('#c0392b', [[600, 140], [760, 140], [760, 260], [600, 260], [600, 140]]);
    pen('#c0392b', [[760, 200], [860, 200]]);
    pen('#c0392b', [[840, 185], [860, 200], [840, 215]]);
    pen('#2e7d32', [[880, 160], [960, 160], [960, 240], [880, 240], [880, 160]]);
    pen('#1f4e9a', [[70, 420], [200, 380], [330, 400], [460, 330], [590, 350], [720, 270]]);
    pen('#2b2f36', [[70, 470], [740, 470]]);
    pen('#2b2f36', [[70, 470], [70, 300]]);
  });
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'meeting-room';
  const props = await pack(ctx, 'rooms/meeting-room.glb');
  const chair = props.getObjectByName('modern_arm_chair_01_prop')!;

  const oak = tiled('oak', [2.2, 0.9], { color: '#e8d6bf', roughness: 0.42, normal: 0.3 });
  const carpet = tiled('carpet', [4, 4], { color: '#6d717a', roughness: 0.95, normal: 0.9 });
  const plaster = tiled('plaster', [3, 1.5], { color: '#ece8e1', roughness: 0.92, normal: 0.4 });
  const accent = tiled('plaster', [3, 1.5], { color: '#5f7891', roughness: 0.9, normal: 0.4 });
  const graphite = surface('#2a2c30', 0.45, 0.6);

  // Shell: carpet, ceiling, a deep blue wall behind the display, plaster right, glass left.
  const floor = part(root, new T.PlaneGeometry(8, 7), carpet, 0, FLOOR, -0.5);
  floor.rotation.x = -Math.PI / 2;
  floor.castShadow = false;
  const ceiling = part(root, new T.PlaneGeometry(8, 7), surface('#f3f3f1', 0.95), 0, CEILING, -0.5);
  ceiling.rotation.x = Math.PI / 2;
  ceiling.castShadow = false;
  const back = -2.15;
  box(root, accent, 6.4, CEILING - FLOOR, 0.1, 0, (CEILING + FLOOR) / 2, back - 0.05).castShadow = false;
  // The right wall has a doorway onto the corridor (z -0.35 to 1.3): people leaving for the
  // simulator's 'away' spot at [4, 1] walk out through it.
  box(root, plaster, 0.1, CEILING - FLOOR, 1.8, 2.6, (CEILING + FLOOR) / 2, -1.25).castShadow = false;
  box(root, plaster, 0.1, CEILING - FLOOR, 1.9, 2.6, (CEILING + FLOOR) / 2, 2.25).castShadow = false;
  box(root, plaster, 0.1, CEILING - 1.35, 1.65, 2.6, (CEILING + 1.35) / 2, 0.475).castShadow = false;
  for (const z of [-0.35, 1.3]) box(root, graphite, 0.14, 1.35 - FLOOR, 0.05, 2.6, (1.35 + FLOOR) / 2, z);
  box(root, graphite, 0.14, 0.05, 1.7, 2.6, 1.35, 0.475);
  box(root, plaster, 0.1, CEILING - FLOOR, 7, 4.4, (CEILING + FLOOR) / 2, -0.5).castShadow = false;

  // The far left: a window onto the city, then a glass wall with a frosted band onto the corridor.
  const view = new T.MeshBasicMaterial({ map: skyline(3), color: new T.Color(1.3, 1.33, 1.38) });
  const window = part(root, new T.PlaneGeometry(2.2, CEILING - FLOOR - 0.3), view, -2.85, (CEILING + FLOOR) / 2 + 0.05, -1.05);
  window.rotation.y = Math.PI / 2;
  window.castShadow = window.receiveShadow = false;
  for (const z of [-2.15, -1.05, 0.05]) box(root, graphite, 0.08, CEILING - FLOOR, 0.06, -2.8, (CEILING + FLOOR) / 2, z);
  const pane = new T.MeshPhysicalMaterial({ color: '#dfe9ee', roughness: 0.05, transmission: 0.9, thickness: 0.01, transparent: true, opacity: 0.25 });
  const frost = new T.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.7, transparent: true, opacity: 0.55 });
  const glassWall = part(root, new T.PlaneGeometry(2.6, CEILING - FLOOR), pane, -2.8, (CEILING + FLOOR) / 2, 1.35);
  glassWall.rotation.y = Math.PI / 2;
  glassWall.castShadow = false;
  const band = part(root, new T.PlaneGeometry(2.6, 0.34), frost, -2.79, 0.55, 1.35);
  band.rotation.y = Math.PI / 2;
  band.castShadow = false;

  // The table: an oak slab on two graphite legs, with a cable tray.
  const top = box(root, oak, TABLE.w, 0.035, TABLE.d, TABLE.x, -0.0175, TABLE.z, 0.008);
  top.receiveShadow = true;
  for (const dx of [-1.05, 1.05]) {
    box(root, graphite, 0.08, 0.7, 0.85, TABLE.x + dx, -0.385, TABLE.z, 0.01);
    box(root, graphite, 0.2, 0.02, 0.95, TABLE.x + dx, FLOOR + 0.01, TABLE.z, 0.006);
  }
  box(root, graphite, 2.0, 0.05, 0.16, TABLE.x, -0.09, TABLE.z, 0.006);

  // On the table: notepads and pens at the seats, a water carafe with glasses, two mugs.
  const glass = new T.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.04, transmission: 1, thickness: 0.004, ior: 1.5, transparent: true, opacity: 0.6 });
  const water = new T.MeshPhysicalMaterial({ color: '#d9eef5', roughness: 0.02, transmission: 1, thickness: 0.08, ior: 1.33, transparent: true, opacity: 0.5 });
  const carafe = new T.Group();
  carafe.position.set(0.55, 0, -0.62);
  part(carafe, new T.LatheGeometry([[0, 0], [0.055, 0], [0.058, 0.02], [0.056, 0.17], [0.034, 0.22], [0.036, 0.25], [0.032, 0.25], [0.03, 0.22], [0.052, 0.17], [0.054, 0.02], [0, 0.004]].map(([r, y]) => new T.Vector2(r, y)), 40), glass, 0, 0, 0);
  part(carafe, new T.CylinderGeometry(0.051, 0.053, 0.13, 32), water, 0, 0.07, 0);
  for (const [dx, dz] of [[0.16, 0.05], [0.2, -0.1], [-0.16, 0.1]]) {
    part(carafe, new T.CylinderGeometry(0.034, 0.03, 0.1, 28, 1, true), glass, dx, 0.05, dz);
    part(carafe, new T.CylinderGeometry(0.03, 0.028, 0.05, 28), water, dx, 0.026, dz);
  }
  footprint(carafe, 0.14, 0.14, true, 0.25);
  root.add(carafe);
  mug(root, 0.95, -0.1, '#f1ede6');
  mug(root, -0.05, -0.95, '#c44536');
  const pads = props.getObjectByName('office_notepads_prop');
  place(props, root, 'binder_notebook', 0.22, 0, -0.02, 0.85, 0.15);
  for (const [x, z, turn] of [[-0.35, -0.85, Math.PI], [0.65, -0.88, Math.PI + 0.1], [1.3, -0.15, 0.1]]) {
    if (pads) {
      const pad = pads.clone();
      pad.position.set(x, 0, z);
      pad.rotation.y = turn;
      pad.scale.setScalar(0.45);
      root.add(pad);
    }
  }

  // Six chairs, on the simulator's seat spots (meeting-room.json): three across, one at the end, two near.
  const seats: [number, number, number][] = [
    [-0.45, -1.42, 0.12], [0.45, -1.48, -0.05], [1.3, -1.4, -0.18],
    [2.15, -0.42, -Math.PI / 2 + 0.1],
    [0.85, 0.62, Math.PI + 0.2], [1.75, 0.58, Math.PI - 0.25],
  ];
  for (const [x, z, turn] of seats) {
    const seat = chair.clone();
    seat.position.set(x, FLOOR, z);
    seat.rotation.y = turn;
    seat.scale.setScalar(0.9);
    root.add(seat);
  }

  // The wall display over a walnut sideboard, the whiteboard, a plant and a clock.
  place(props, root, 'modern_wooden_cabinet', 0.25, FLOOR, back + 0.3, 0.8, 0);
  const slide = agenda();
  let shownMinutes = -1;
  let lastRun: unknown;
  const display = new T.MeshPhysicalMaterial({
    color: '#05070a', roughness: 0.15, clearcoat: 1, emissive: 0xffffff, emissiveMap: slide, emissiveIntensity: ctx.hdr ? 1.4 : 0.85,
  });
  box(root, surface('#0d0e10', 0.35), 1.7, 0.98, 0.04, 0.25, 0.75, back + 0.03, 0.006);
  const screen = part(root, new T.PlaneGeometry(1.64, 0.92), display, 0.25, 0.75, back + 0.052);
  screen.castShadow = false;
  const board = part(root, new T.PlaneGeometry(1.4, 0.9), new T.MeshPhysicalMaterial({ map: whiteboard(), roughness: 0.25, clearcoat: 0.7 }), 2.54, 0.7, -1.25);
  board.rotation.y = -Math.PI / 2;
  board.castShadow = false;
  box(root, surface('#c7c9cc', 0.3, 0.8), 0.03, 0.94, 1.44, 2.56, 0.7, -1.25);
  box(root, surface('#c7c9cc', 0.3, 0.8), 0.06, 0.03, 1.2, 2.51, 0.24, -1.25);
  place(props, root, 'potted_plant_01', -2.3, FLOOR, -1.75, 1.05, 0.4);
  // An air monitor that shows the room's CO2 (air/state) as it climbs.
  const sensor = canvasTexture(320, 200, () => {});
  let shownPpm = -1;
  // The table display: CO2 on its own, or CO2 small above the meeting's time left while a meeting runs.
  let airPpm = 640, meetingLeft: number | undefined;
  const drawSensor = () => {
    const c = (sensor.image as HTMLCanvasElement).getContext('2d')!;
    const colour = airPpm < 800 ? '#7ee2a8' : airPpm < 1200 ? '#ffd166' : '#ff6b6b';
    c.textAlign = 'left';
    c.fillStyle = '#101418';
    c.fillRect(0, 0, 320, 200);
    c.fillStyle = colour;
    c.beginPath();
    c.arc(34, 40, 10, 0, Math.PI * 2);
    c.fill();
    c.font = `600 26px ${FONT}`;
    c.fillStyle = '#c4cfdc';
    if (meetingLeft === undefined) {
      c.fillText('CO2', 56, 50);
      c.font = `700 64px ${FONT}`;
      c.fillStyle = colour;
      c.fillText(String(Math.round(airPpm)), 26, 130);
      c.font = `500 24px ${FONT}`;
      c.fillStyle = '#9aa3ad';
      c.fillText('ppm', 26, 170);
    } else {
      c.fillText(`CO2 ${Math.round(airPpm)}`, 56, 50);
      const minutes = Math.max(0, Math.ceil(meetingLeft / 60));
      c.font = `700 60px ${FONT}`;
      c.fillStyle = meetingLeft <= 0 ? '#ff6b6b' : meetingLeft <= 300 ? '#ffd166' : '#f4efe6';
      c.fillText(meetingLeft <= 0 ? 'Time' : `${minutes} min`, 26, 132);
      c.font = `500 24px ${FONT}`;
      c.fillStyle = '#9aa3ad';
      c.fillText(meetingLeft <= 0 ? 'meeting over' : 'left in meeting', 26, 172);
    }
    sensor.needsUpdate = true;
  };
  drawSensor();
  // A small air monitor on the table, its screen turned toward the room.
  const monitor = new T.Group();
  monitor.position.set(0.02, 0, -0.66);
  monitor.rotation.y = -0.25;
  box(monitor, surface('#ecebe7', 0.45), 0.15, 0.1, 0.045, 0, 0.05, 0, 0.012);
  const readout = part(monitor, new T.PlaneGeometry(0.13, 0.081), new T.MeshBasicMaterial({ map: sensor, color: new T.Color(ctx.hdr ? 1.5 : 1, ctx.hdr ? 1.5 : 1, ctx.hdr ? 1.5 : 1) }), 0, 0.052, 0.0232);
  readout.castShadow = false;
  footprint(monitor, 0.15, 0.05, false, 0.3);
  root.add(monitor);
  place(props, root, 'wall_clock', 1.95, 1.4, back + 0.02, 0.9, 0);
  const clock = props.getObjectByName('wall_clock_prop');
  if (clock) clock.rotation.x = Math.PI / 2;

  // A linear pendant over the table: you see its glowing diffuser; spots and fills do the lighting.
  const pendant = new T.Group();
  pendant.position.set(TABLE.x, CEILING - 0.55, TABLE.z);
  box(pendant, graphite, 2.2, 0.05, 0.09, 0, 0, 0, 0.01);
  const diffuser = part(pendant, new T.PlaneGeometry(2.14, 0.06), new T.MeshBasicMaterial({ color: new T.Color('#fff3e2').multiplyScalar(ctx.hdr ? 4 : 1.8) }), 0, -0.026, 0);
  diffuser.rotation.x = Math.PI / 2;
  diffuser.castShadow = false;
  for (const dx of [-0.9, 0.9]) part(pendant, new T.CylinderGeometry(0.002, 0.002, 0.55, 4), graphite, dx, 0.3, 0).castShadow = false;
  root.add(pendant);
  const fills: T.Light[] = [];
  for (const dx of [-0.8, 0.8]) {
    const fill = new T.PointLight('#fff1de', ctx.hdr ? 1.8 : 1.2, 5, 1.6);
    fill.position.set(TABLE.x + dx, CEILING - 0.65, TABLE.z);
    fills.push(fill);
    root.add(fill);
  }
  const daylight = new T.PointLight('#e3ecff', ctx.hdr ? 2.2 : 1.4, 6, 1.4);
  daylight.position.set(-2.4, 1.1, -1.05);
  fills.push(daylight);
  root.add(daylight, new T.HemisphereLight('#eef1f6', '#5a5650', ctx.hdr ? 0.3 : 0.55));

  return {
    root,
    sky: '#20262e',
    exposure: 1,
    environment: { url: 'rooms/meeting-room.hdr', intensity: 0.5, rotation: 0.4 },
    // The pendant's downlight: soft, warm-neutral, straight over the robot and the table.
    // It sits above the ceiling (which casts no shadow) because the stage's shadow camera starts at 2 m.
    sun: { color: '#fff0dc', intensity: 7, position: [-0.1, 3.2, -0.25], target: [-0.3, 0, -0.1], angle: 0.42, penumbra: 0.9 },
    // sim/stage only says when a new simulator run starts, so a finished meeting's countdown is cleared.
    topics: ['air/state', 'work/calendar', 'sim/stage'],
    onTopic(topic, message) {
      if (topic === 'sim/stage') {
        const run = (message as { run?: unknown })?.run;
        // The first stage only says which run is on: the room may open in the middle of one.
        if (lastRun === undefined) { lastRun = run; return; }
        if (run !== lastRun) {
          lastRun = run;
          if (meetingLeft !== undefined || shownMinutes !== -1) {
            meetingLeft = undefined;
            shownMinutes = -1;
            drawAgenda((slide.image as HTMLCanvasElement).getContext('2d')!);
            slide.needsUpdate = true;
            drawSensor();
          }
        }
        return;
      }
      if (topic === 'work/calendar') {
        const left = Number((message as { ends_in_s?: unknown })?.ends_in_s);
        const minutes = Number.isFinite(left) ? Math.max(0, Math.ceil(left / 60)) : -1;
        if (minutes !== shownMinutes) {
          shownMinutes = minutes;
          meetingLeft = minutes < 0 ? undefined : left;
          drawSensor();
          drawAgenda((slide.image as HTMLCanvasElement).getContext('2d')!, minutes < 0 ? undefined : left);
          slide.needsUpdate = true;
        }
        return;
      }
      const ppm = Number((message as { co2_ppm?: unknown })?.co2_ppm);
      if (Number.isFinite(ppm) && Math.abs(ppm - shownPpm) >= 10) {
        shownPpm = airPpm = ppm;
        drawSensor();
      }
    },
    quality(level) {
      fills.forEach((fill, i) => { fill.visible = level !== 'low' || i === 0; });
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}
