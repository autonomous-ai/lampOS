export declare const CATALOG: {
  topics: Record<string, { group: string; kind: "latest" | "event" | "unknown"; summary: string; type: string; fields: Array<Record<string, string>>; example: unknown }>;
  services: Record<string, { summary: string; request: Array<{ name: string; type: string; meaning: string }>; response: string; example: { request: unknown; response: unknown }; refused?: string }>;
  stays_on_the_robot: number;
};
