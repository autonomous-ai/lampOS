// Every room Mirror can show, in gallery order. A room's id is the simulator's place id (sdk/scenes/<id>.json),
// so `pai sim scene <id>` and the gallery agree. Each room but the built-in morning office is its own lazy pack:
// load() imports the room's module and its art only when someone goes there, so the first page stays light.
//
// A room is built for any robot: it supplies a work surface at y = 0 (metres, x right, z towards the viewer),
// with the robot standing at about (-0.42, 0, -0.1), and its own light. The robot itself comes from the profile.
import type * as T from 'three';
import type { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import type { Quality } from '../quality.ts';

export type Vec3 = [number, number, number];

/** What a room's loader gets from the stage. */
export type RoomContext = {
  scene: T.Scene;
  renderer: T.WebGLRenderer;
  camera: T.PerspectiveCamera;
  /** The stage's glTF loader, meshopt ready. */
  loader: GLTFLoader;
  /** Float buffers and post effects are on (medium or high quality). */
  hdr: boolean;
  quality: Quality;
};

/** The room's key light, drawn by the stage's one shadowed spot light. */
export type RoomSun = {
  color: string;
  /** Candela-ish, as the morning office's 16. */
  intensity: number;
  position: Vec3;
  target: Vec3;
  /** Cone half-angle in radians. */
  angle: number;
  penumbra?: number;
  /** Throw window-pane shadows (the morning office does). */
  panes?: boolean;
};

export type RoomBuild = {
  /** Everything the room adds. The stage adds it to the scene and removes it on leaving. */
  root: T.Object3D;
  sun?: RoomSun;
  /** Background colour behind everything. */
  sky?: string;
  exposure?: number;
  /** An equirectangular .hdr for reflections, served beside index.html. */
  environment?: { url: string; intensity?: number; rotation?: number };
  /** Called every frame with seconds since the room opened (0 under reduced motion) and the frame's seconds. */
  update?(t: number, dt: number): void;
  /** Bus topics the room reacts to while it is shown (a moment's events: the cat's state, a doorbell, a scene). */
  topics?: string[];
  /** Each message on one of `topics`, while the room is shown. */
  onTopic?(topic: string, message: unknown): void;
  /** The stage changed its quality level: drop or restore costly parts. */
  quality?(level: Quality): void;
  dispose(): void;
};

export type Room = {
  id: string;
  label: string;
  /** The gallery's picture, served beside index.html. */
  picture: string;
  order: number;
  /** Built entirely in code: no .glb pack, only its panorama and surfaces (a prefetcher fetches just those). */
  procedural?: boolean;
  /** The built-in morning office has no loader: the stage builds it. */
  load?(): Promise<{ build(ctx: RoomContext): Promise<RoomBuild> }>;
};

export const HOME = 'home-office-morning';

export const ROOMS: Room[] = ([
  { id: HOME, label: 'Home office · Morning', picture: 'morning.jpg', order: 0 },
  {
    id: 'open-office', label: 'Office · Team desk', picture: 'rooms/open-office.jpg', order: 10,
    load: () => import('./open-office.ts'),
  },
  {
    id: 'meeting-room', label: 'Meeting room', picture: 'rooms/meeting-room.jpg', order: 11,
    load: () => import('./meeting-room.ts'),
  },
  {
    id: 'kitchen-counter', label: 'Kitchen counter', picture: 'rooms/kitchen-counter.jpg', order: 12,
    load: () => import('./kitchen-counter.ts'),
  },
  {
    id: 'bedside-table', label: 'Bedside table · Night', picture: 'rooms/bedside-table.jpg', order: 13,
    load: () => import('./bedside-table.ts'),
  },
  {
    id: 'living-room', label: 'Living room · Evening', picture: 'rooms/living-room.jpg', order: 14,
    load: () => import('./living-room.ts'),
  },
  {
    id: 'hotel-front-desk', label: 'Hotel front desk', picture: 'rooms/hotel-front-desk.jpg', order: 40,
    load: () => import('./hotel-front-desk.ts'),
  },
  {
    id: 'office-reception', label: 'Office reception', picture: 'rooms/office-reception.jpg', order: 50,
    load: () => import('./office-reception.ts'),
  },
  {
    id: 'music-corner', label: 'Music corner', picture: 'rooms/music-corner.jpg', order: 60,
    load: () => import('./music-corner.ts'),
  },
  {
    id: 'photo-booth', label: 'Photo booth', picture: 'rooms/photo-booth.jpg', order: 70,
    load: () => import('./photo-booth.ts'),
  },
  {
    id: 'cat-desk', label: 'Cat on the desk', picture: 'rooms/cat-desk.jpg', order: 80,
    load: () => import('./cat-desk.ts'),
  },
  {
    id: 'shop-counter', label: 'Shop counter', picture: 'rooms/shop-counter.jpg', order: 90,
    load: () => import('./shop-counter.ts'),
  },
  {
    id: 'museum-exhibit', label: 'Museum exhibit', picture: 'rooms/museum-exhibit.jpg', order: 91, procedural: true,
    load: () => import('./museum-exhibit.ts'),
  },
] as Room[]).sort((a, b) => a.order - b.order);

export const roomOf = (id: string | undefined | null) => ROOMS.find(room => room.id === id);
