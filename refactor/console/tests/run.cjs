'use strict';
// Each test has its own process so fixture mutations cannot leak between suites.
const {spawnSync}=require('node:child_process');
const {join}=require('node:path');
const flags=process.argv.slice(2);
if(flags.length>1||flags.length===1&&flags[0]!=='--browser'){
  throw new Error('usage: node run.cjs [--browser]');
}
const suites=['health','incidents','paths','state','transport','rounds','review','attribution','analysis'];
if(flags.includes('--browser'))suites.push('surface','desktop','portal','cadence');
for(const name of suites){
  const result=spawnSync(process.execPath,[join(__dirname,name+'.cjs')],{
    stdio:'inherit',shell:false,env:{...process.env,U60_SSH_HOST:''}
  });
  if(result.error)throw result.error;
  if(result.status!==0)process.exit(result.status||1);
}
console.log('PASS '+suites.length+' offline suites');
