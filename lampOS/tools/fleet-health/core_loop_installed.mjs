// Offline checks for installed-core-loop-build/1, mirroring the saved producer
// proof. Raw units/drop-ins are verified by the producer and are not exported.
const parts = ['lamp-voice','lamp-policy','lamp-skills','lamp-world'];
const names = [...parts,'lamp-name'];
const keys = {
  'lamp-voice':['LAMP_HEARD_CALL_TAKES_NEXT_LINE','LAMP_REMINDER_WAITS_FOR_POLICY',
    'LAMP_SECOND_PREPARED','LAMP_SIMPLE_CALL','LAMP_VOICE_ASK_POLICY','LAMP_VOICE_GOALS','LAMP_VOICE_WORLD_CONTEXT'],
  'lamp-policy':['LAMP_REMINDER_WAITS_FOR_POLICY'],
  'lamp-skills':['LAMP_REMINDER_WAITS_FOR_POLICY','LAMP_SKILLS_ASK'],
  'lamp-world':['LAMP_WORLD'], 'lamp-name':[],
};
const endpoint = 'LAMP_ENDPOINT_CALLED_QUESTION';
// installed-core-loop-build/1 uses the unchanged, reviewed R0/R show producer.
const showScriptHash = 'c62258cd50e46ff73625090aa53b4d2b211b2da50696e575a7a1b4d32fb784cf';
const object = v => v !== null && typeof v === 'object' && !Array.isArray(v);
const exactKeys = (v, wanted) => object(v) && Object.keys(v).length === wanted.length && wanted.every(k=>Object.hasOwn(v,k));
const hash = v => typeof v === 'string' && /^[a-f0-9]{64}$/.test(v);
const natural = v => Number.isSafeInteger(v) && v >= 0;
const same = (a,b) => {
  if (a === b) return true;
  return object(a) && object(b) && exactKeys(a,Object.keys(b)) && Object.keys(a).every(k=>same(a[k],b[k]));
};

export function installedIdentity(builds) {
  const receipt = builds?.installed_pair, build = receipt?.build;
  return exactKeys(builds,['installed','installed_pair']) &&
    exactKeys(receipt,['schema','build','sha256','capability']) &&
    receipt.schema === 'installed-core-loop-build/1' && receipt.capability === 'core-loop-r0-r/1' &&
    exactKeys(build,['sequence','commit']) && natural(build.sequence) && build.sequence > 0 &&
    typeof build.commit === 'string' && /^[a-f0-9]{40}$/.test(build.commit) && same(builds.installed,build) &&
    exactKeys(receipt.sha256,parts) && parts.every(n=>hash(receipt.sha256[n]));
}

function expectedFlags(name, observed, initial) {
  const flags = {...initial.running[name].flags};
  if (observed === 'initial' || name === 'lamp-name') return flags;
  for (const key of keys[name]) flags[key] = observed === 'R' ? 'on' : 'off';
  if (name === 'lamp-voice') Object.assign(flags,{LAMP_SECOND_PREPARED:'off',LAMP_SIMPLE_CALL:'on'});
  if (name === 'lamp-skills') flags.LAMP_SKILLS_ASK = observed === 'R' ? 'policy' : 'skip';
  if (name === 'lamp-world' && observed === 'R0') flags.LAMP_WORLD = 'unset';
  return flags;
}

function showMatches(proof, observed, initial) {
  const verification=proof.arm_verification, show=verification?.show;
  if (verification?.status !== 'verified' || verification.arm !== observed ||
      verification.loop !== ({R0:'off',R:'on',initial:'initial'}[observed]) ||
      verification.show_script_sha256 !== showScriptHash ||
      verification.show_script_sha256 !== initial.arm_verification?.show_script_sha256 ||
      show?.schema !== 'core-loop-show/1' || show.unit_count !== 4 || show.switch_count !== 11 ||
      !exactKeys(show.units,parts)) return false;
  return parts.every(name=>{
    const unit=show.units[name], running=proof.running[name];
    if (!object(unit) || unit.pid !== running.pid || unit.running_sha256 !== running.sha256 ||
        unit.path !== `/opt/lampOS/${name.slice(5)}/current/${name}` || unit.gate_by_rule !== false) return false;
    return running.active ? unit.state === 'active' && unit.values_from === 'process' &&
      same(unit.switches,Object.fromEntries(keys[name].map(k=>[k,running.flags[k]]))) :
      unit.state === 'inactive' && unit.values_from === 'none' && same(unit.switches,{LAMP_WORLD:'not-running'});
  });
}

function validProof(proof, observed, initial, builds, manifest) {
  if (!object(proof) || proof.status !== 'verified' || proof.observed_arm !== observed ||
      proof.manifest_sha256 !== manifest || proof.updater_lock !== true ||
      !same(proof.installed,builds.installed) || !same(proof.installed_pair,builds.installed_pair) ||
      Object.hasOwn(proof,'integration') || Object.hasOwn(proof,'candidate') ||
      !hash(proof.boot_sha256) || proof.boot_sha256 !== initial.boot_sha256 ||
      !hash(proof.controller_sha256) || proof.controller_sha256 !== initial.controller_sha256 ||
      !exactKeys(proof.installed_sha256,names) || !same(proof.installed_sha256,initial.installed_sha256) ||
      !exactKeys(proof.running,names) || !exactKeys(initial.running,names)) return false;
  for (const name of names) {
    const running=proof.running[name], original=initial.running[name], disk=proof.installed_sha256[name];
    const flagKeys=name === 'lamp-voice' ? [...keys[name],endpoint] : keys[name];
    if (!hash(disk) || (name !== 'lamp-name' && disk !== builds.installed_pair.sha256[name]) ||
        !object(running) || !object(original) || !exactKeys(original.flags,flagKeys) ||
        !exactKeys(running,['pid','active','source','sha256','starttime','flags','gate_by_rule']) ||
        !natural(running.pid) || typeof running.active !== 'boolean' || running.gate_by_rule !== false ||
        !exactKeys(running.flags,flagKeys) ||
        Object.values(running.flags).some(v=>!['on','off','unset','skip','policy'].includes(v)) ||
        !same(running.flags,expectedFlags(name,observed,initial))) return false;
    const active=name === 'lamp-world' ? (observed === 'initial' ? original.active : observed === 'R') : true;
    if (typeof active !== 'boolean' || running.active !== active) return false;
    if (active) {
      if (running.pid <= 0 || !natural(running.starttime) || running.source !== 'installed' || running.sha256 !== disk) return false;
    } else if (running.pid !== 0 || running.starttime !== null || running.source !== 'none' ||
        running.sha256 !== null || !same(running.flags,{LAMP_WORLD:'unset'})) return false;
  }
  return showMatches(proof,observed,initial);
}

export function installedReceiptsValid(report) {
  const blocks=report.blocks, checks=report.build_checks;
  if (!blocks.length || blocks.length%2 !== 0 || !Array.isArray(checks) || !checks.length ||
      report.measurement_failure !== null || report.restoration_failure !== null) return false;
  const initial=checks[0], builds=blocks[0].builds, manifest=blocks[0].manifest_sha256;
  if (!object(initial) || !hash(manifest) || !installedIdentity(builds)) return false;
  let index=0, previous='initial';
  for (const [i,block] of blocks.entries()) {
    const arm=i%2 ? 'new' : 'baseline', observed=arm === 'baseline' ? 'R0' : 'R';
    if (block.block !== i || block.pair !== Math.floor(i/2) || block.arm !== arm ||
        !same(block.builds,builds) || block.manifest_sha256 !== manifest) return false;
    const take=(phase,state)=>{
      const proof=checks[index++];
      return proof?.phase === phase && proof.arm === arm && validProof(proof,state,initial,builds,manifest) ? proof : null;
    };
    if (!take('before_transition',previous)) return false;
    const before=take('before_playback',observed);
    if (!before || !same(block.arm_verification,before.arm_verification)) return false;
    // Optional diagnostics have their own guard in the producer's ordered stream.
    const diagnostic=Object.hasOwn(block,'diagnostics') ? take('before_diagnostics',observed) : null;
    if (Object.hasOwn(block,'diagnostics') && !diagnostic) return false;
    const after=take('after_block',observed);
    // Each observation binds its own process/show. The producer does not
    // promise a continuous PID across playback; do not invent that contract.
    if (!after) return false;
    previous=observed;
  }
  const restored=checks[index++];
  if (index !== checks.length || restored?.phase !== 'after_restore' || restored.arm !== 'baseline' ||
      restored.restoration !== 'initial_installed_configuration_and_world_state' ||
      !validProof(restored,'initial',initial,builds,manifest)) return false;
  // Restarts may change PID/start time at restoration, but not configuration,
  // binary identity, flags, or the initial world active state.
  return names.every(n=>['active','source','sha256','flags','gate_by_rule'].every(k=>same(restored.running[n][k],initial.running[n][k])));
}
