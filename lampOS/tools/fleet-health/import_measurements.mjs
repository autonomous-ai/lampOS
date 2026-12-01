#!/usr/bin/env node
// Local, read-only input adapter. No network or device access; no external packages.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import {fileURLToPath} from 'node:url';
import {randomBytes} from 'node:crypto';

const root=path.dirname(fileURLToPath(import.meta.url));
const MAX_BYTES=24*1024*1024;
const realm=vm.createContext({window:{},Intl,Date});
for(const name of ['catalog.js','experience.js','health_reports.js','crash_reports.js','loader.js']) {
  vm.runInContext(fs.readFileSync(path.join(root,name),'utf8'),realm,{filename:name,timeout:5000});
}
const {HealthData,LampExperience}=realm.window;

export function readJSON(filename) {
  const file=fs.openSync(filename,'r');
  try {
    const stat=fs.fstatSync(file);
    if(!stat.isFile() || stat.size>MAX_BYTES)throw new Error('Input must be a regular JSON file of at most 24 MiB.');
    const bytes=fs.readFileSync(file);
    if(bytes.length>MAX_BYTES)throw new Error('Input exceeds 24 MiB.');
    return HealthData.parse(bytes.toString('utf8'));
  } finally {fs.closeSync(file);}
}

export function mergeMeasurements(dashboard, incoming, importedAt=new Date().toISOString()) {
  const current=HealthData.validate(dashboard);
  const added=LampExperience.validate(incoming,current.lamps.map(lamp=>lamp.id));
  const measurements=LampExperience.validate({schema:LampExperience.schema,records:[...current.measurements.records,...added.records]},current.lamps.map(lamp=>lamp.id));
  return HealthData.validate({...current,generatedAt:importedAt,measurements});
}

export function writeSnapshot(filename, data) {
  const canonical=HealthData.validate(data);
  const encoded=JSON.stringify(canonical)+'\n';
  if(Buffer.byteLength(encoded)>MAX_BYTES)throw new Error('Merged snapshot exceeds 24 MiB.');
  const directory=path.dirname(filename);
  fs.mkdirSync(directory,{recursive:true,mode:0o700});
  if(fs.lstatSync(directory).isSymbolicLink() || (fs.existsSync(filename)&&fs.lstatSync(filename).isSymbolicLink()))throw new Error('Output must not be a symbolic link.');
  const temporary=path.join(directory,`.scorecard-${randomBytes(12).toString('hex')}.tmp`);
  let file;
  try {
    file=fs.openSync(temporary,'wx',0o600);
    fs.writeFileSync(file,encoded);
    fs.fsyncSync(file);
    fs.closeSync(file);file=undefined;
    fs.renameSync(temporary,filename);
  } finally {
    if(file!==undefined)fs.closeSync(file);
    if(fs.existsSync(temporary))fs.unlinkSync(temporary);
  }
  return canonical.measurements.records.length;
}

function isMainScript() {
  if(!process.argv[1])return false;
  try {return fs.realpathSync(fileURLToPath(import.meta.url))===fs.realpathSync(process.argv[1]);}
  catch {return false;} // Importing from stdin/eval has no entry file.
}
if(isMainScript()) {
  const args=process.argv.slice(2);
  if(args.length<1 || args.length>2 || args[0]==='--help') {
    console.log('Usage: node import_measurements.mjs MEASUREMENTS.json [DASHBOARD.json]\nWrites only data/local/dashboard.json. The optional dashboard supplies the lamp inventory and existing evidence.');
    process.exitCode=args[0]==='--help'?0:2;
  } else {
    try {
      const output=path.join(root,'data/local/dashboard.json');
      const dashboard=readJSON(args[1]||output);
      const merged=mergeMeasurements(dashboard,readJSON(args[0]));
      const count=writeSnapshot(output,merged);
      console.log(`Imported ${count} aggregate measurements into the ignored local snapshot.`);
    } catch(error) {
      // Keep rejected file contents and machine paths out of terminal/CI logs,
      // including future validation errors that may contain input excerpts.
      console.error(`Import refused: ${error.code?'local file unavailable':error.message==='The file is not valid JSON.'?'invalid JSON input':'invalid or unsupported local data'}.`);
      process.exitCode=1;
    }
  }
}
