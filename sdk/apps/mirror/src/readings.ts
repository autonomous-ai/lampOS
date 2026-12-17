const airFields = [
  ['CO₂', 'ppm', 'co2_ppm'],
  ['PM2.5', 'µg/m³', 'pm2_5'],
  ['Temperature', '°C', 'temperature_c', 'temperature'],
  ['Humidity', '%', 'humidity_pct', 'humidity'],
] as const;

export function airReadings(message: unknown): [string,string][] {
  if (!message || typeof message !== 'object') return [];
  const data = message as Record<string,unknown>;
  return airFields.flatMap(([label,unit,...keys]): [string,string][] => {
    const n = keys.map(key => data[key]).find(Number.isFinite);
    return typeof n === 'number' ? [[label, Math.round(n*10)/10 + ' ' + unit]] : [];
  });
}

export function touchReading(message: unknown) {
  const data = message as { active_names?: unknown; name?: unknown; source?: unknown };
  const names = Array.isArray(data?.active_names) ? data.active_names.filter(n => typeof n === 'string') : [];
  const pad = names.join(', ') || data?.name || data?.source;
  return typeof pad === 'string' ? 'Touched · ' + pad : 'Touch detected';
}
