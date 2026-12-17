import {test} from 'node:test';
import assert from 'node:assert/strict';
import {airReadings, touchReading} from '../../src/readings.ts';

test('Feel preserves zeroes and handles both sets of units without inventing missing readings', () => {
  assert.deepEqual(airReadings({co2_ppm: 612, pm2_5: 0, temperature: 24.5, humidity: 46}),
    [['CO₂','612 ppm'], ['PM2.5','0 µg/m³'], ['Temperature','24.5 °C'], ['Humidity','46 %']]);
  assert.deepEqual(airReadings({temperature_c: -1.12, humidity_pct: 0, co2_ppm: NaN}),
    [['Temperature','-1.1 °C'], ['Humidity','0 %']]);
  assert.deepEqual(airReadings(null), []);
});

test('Touch identifies multiple pads and falls back to a source without assuming a head', () => {
  assert.equal(touchReading({active_names:['left','right']}), 'Touched · left, right');
  assert.equal(touchReading({source:'palm'}), 'Touched · palm');
  assert.equal(touchReading(null), 'Touch detected');
});
