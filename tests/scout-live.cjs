'use strict';
// Exercise the real coach entrypoints with only the platform and DOM stubbed.
// No WebView, captured pixels, network calls, player files or audio.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const {turn,db}=require('./rounds.cjs');
const noop=()=>{},empty=()=>({units:[],shop:[],traits:{}});
const fields={autoScout:{checked:true},hudEnabled:{checked:true},fieldMarks:{checked:true},matchLog:{checked:false}};
const core=file=>require('../ui/'+file);
const sent=[],clicks=[];
const context=vm.createContext({
  db,E:core('engine'),Engine:core('engine'),Season:core('season'),SeasonRules:core('season-rules'),Tempo:core('tempo'),Playbook:core('playbook'),
  Smeech:core('smeech'),Synergy:core('synergy'),Outlook:core('outlook'),TeamChoice:core('team-choice'),
  Timeline:{clear:noop,observe:noop,idle:noop,stale:noop,usage:noop,local:noop},
  Journal:{interrupt:noop,track:noop,observe:noop,token:noop},Mains:{stamp:()=>'',reset:noop,pinned:()=>true},
  Notebook:{match:()=>[],recall:()=>''},Settings:{goal:'balance'},TargetScan:{pending:false},
  document:{addEventListener:(type,fn)=>{if(type==='click')clicks.push(fn);}},
  $:selector=>fields[selector.slice(1)],dialog:{open:false},short:s=>s,clearTimeout,setTimeout,
  manual:empty(),excluded:empty(),choices:null,live:true,mismatch:false,source:'live',lastBoard:'',signal:'',
  heroes:Object.fromEntries(db.heroes.map(h=>[h.id,h])),items:{},auto:empty(),state:null,
  native:{},send:(type,data)=>sent.push({type,data}),tab:'live',render:()=>paint(),setStatus:noop
});
const coach=vm.runInContext(['scout','scout-cells','coach'].map(name=>
  fs.readFileSync(require.resolve('../ui/'+name+'.js'),'utf8')).join('\n')+'\nCoach',context);
const frame=turn('buy',{hp:69,shopComplete:true,gold:50,timer:16,shop:[],bench:[]}).b;
const own={...frame,match:true,width:2560,height:1440,pieces:frame.pieces.map(([name,slot,star,x,y,confidence])=>
  ({name,slot,star,x,y,confidence}))};
const opponent={...own,scout:true,units:['4558'],pieces:[{...own.pieces[0],star:2,preview:'private'}],player:'private'};
let serial=0;
function paint(){
  const b=coach.merge({...empty(),units:[...context.auto.units],shop:[...context.auto.shop]});
  coach.update(b,context.E.rank(db,b));
}
function read(f=own){
  const data={source:'live',serial:++serial,frame:structuredClone(f),rolling:f.rolling};
  coach.advance(data);
  context.state=context.E.stabilize(context.state,data.frame,Date.now());
  context.auto=context.state.board;
  paint();
  return coach.current();
}
function shown(q,offset=0){
  coach.receive('scoutShown',{round:q.b.round,serial:serial+offset,token:q.scout.token});
}
{
  const pair=(x1,x2)=>({...opponent,units:['4558','4569'],pieces:[
    {...opponent.pieces[0],x:x1,y:512},{...own.pieces[1],x:x2,y:317}
  ]});
  const left=pair(319,368),right=pair(709,604),fresh=()=>/画面[左右]侧/.test(context.signal);
  coach.reset();
  const start=sent.length,current=read(),original=JSON.stringify(current.context);
  shown(current);
  coach.scouted(left);
  assert.match(context.signal,/画面左侧有两星凯尔和两星约里克/);
  assert.ok(!coach.overlayPlan());
  coach.scouted(right);
  assert.match(context.signal,/画面右侧有两星凯尔和两星约里克/);
  assert.doesNotMatch(context.signal,/左侧|对位|前排|换边|同行|格|private/);
  coach.scouted(opponent);
  assert.ok(!fresh());
  coach.scouted(left);
  const back=read();
  assert.ok(!fresh()&&!back.b.rivals.some(Boolean));
  assert.equal(JSON.stringify(back.context),original);
  assert.doesNotMatch(JSON.stringify([sent.slice(start),coach.overlayPlan(),coach.scoutEvidence()]),/画面[左右]侧|private/);
  for(const event of ['suspended','shopDirty','live','error','held','round','layout','disable','lineup','unreadable','reset']){
    coach.reset();
    read();
    coach.scouted(right);
    assert.ok(fresh());
    if(event==='held')coach.scouted(left,true);
    else if(event==='round')coach.scouted({...left,round:'4-3'});
    else if(event==='layout')coach.scouted({...left,width:1920,height:1080});
    else if(event==='disable'){fields.autoScout.checked=false;coach.clearIntel();fields.autoScout.checked=true;}
    else if(event==='unreadable')coach.scouted({...left,pieces:[]});
    else if(event==='reset')coach.reset();
    else if(event==='lineup')coach.receive('frame',{frame:{lineupPage:'checking'}});
    else coach.receive(event,null);
    assert.ok(!fresh(),event);
  }
  coach.reset();
  read();
  let expire;
  context.setTimeout=(fn,ms)=>{assert.equal(ms,5000);expire=fn;return 1;};
  coach.scouted(left);
  context.setTimeout=setTimeout;
  assert.ok(fresh());
  expire();
  assert.ok(!fresh(),'no further frames must also withdraw the screen note');
  coach.reset();
}
{
  const current=read(),original=JSON.stringify(current.context),plan=coach.overlayPlan();
  assert.match(plan.brief.insight,/两星凯尔/);
  assert.equal(plan.scoutHint.token,current.scout.token);
  shown(current);
  coach.scouted(opponent);
  assert.equal(coach.overlayPlan(),undefined);
  assert.ok(context.state.held&&!coach.current().scout);
  assert.equal(coach.scoutEvidence().stars[0].star,2);
  assert.equal(coach.scoutEvidence().cells.length,0);
  const result=read({...own,economy:{...own.economy,timer:9}});
  assert.ok(result.scout.returned);
  assert.equal(coach.overlayPlan().scoutHint.returned,true);
  assert.notEqual(coach.overlayPlan().scoutHint.token,current.scout.token);
  assert.match(coach.overlayPlan().brief.insight,/见到两星凯尔/);
  assert.equal(result.b.rivals.filter(Boolean).length,0);
  assert.equal(JSON.stringify(result.context),original);
  assert.ok(!JSON.stringify(sent).includes('private'));
  assert.ok(sent.every(m=>m.type==='targets'));
  assert.ok(!read({...own,shop:['4558']}).scout);
  assert.ok(!read().scout);
}
{
  coach.reset();
  shown(read());
  coach.scouted(opponent);
  coach.scouted({...opponent,pieces:[{...opponent.pieces[0],star:1}]});
  const fresh=read({...own,economy:{...own.economy,timer:6}});
  assert.match(fresh.scout.title,/见到一星凯尔，先按原计划/);
  assert.equal(coach.overlayPlan().brief.insight,fresh.scout.title);
  assert.doesNotMatch(fresh.scout.detail,/两星凯尔|先靠|先补|同行/);
  assert.ok(!read({...own,economy:{...own.economy,timer:4}}).scout);
  assert.ok(!coach.overlayPlan()?.scoutHint);
}
{
  coach.reset();
  const current=read();
  shown(current,-1);
  coach.scouted(opponent);
  assert.ok(!read().scout,'a stale display receipt cannot open an answer, and a known card needs no question');
  coach.reset();
  const active=read();
  shown(active);
  coach.scouted({...opponent,pieces:[]});
  assert.match(read().scout.title,/没看清/);
  coach.receive('suspended',null);
  assert.ok(!read().scout);
}
{
  coach.reset();
  const current=read();
  coach.scoutVisible(current.scout.token);
  const button={dataset:{coach:'muteScout',id:String(current.scout.token)},isConnected:true,closest:()=>true};
  for(const click of clicks)click({target:{closest:s=>s==='[data-coach]'?button:null}});
  assert.ok(!read().scout);
  fields.autoScout.checked=false;
  coach.clearIntel();
  coach.scouted(opponent);
  assert.ok(!read().scout);
  fields.autoScout.checked=true;
  assert.ok(!read().scout);
  coach.reset();
  assert.ok(read().scout);
}
{
  for(const patch of [{width:1920,height:1080},{round:'4-3'},{rolling:true},{combat:true},{shop:['4558']},
    {shop:['4569']},{shopComplete:false},{economy:{...own.economy,hp:35}},{choices:['1']}]){
    coach.reset();
    read();
    const current=read();
    shown(current);
    coach.scouted(opponent);
    assert.ok(!read({...own,...patch}).scout?.returned,JSON.stringify(patch));
    const hud=coach.overlayPlan();
    assert.ok(!hud?.scoutHint?.returned,JSON.stringify(patch));
    assert.doesNotMatch(hud?.brief?.insight||'',/见到两星凯尔|没看清凯尔/);
  }
}
{
  const other={...opponent,units:['4569'],pieces:[{...opponent.pieces[0],name:'4569'}]};
  for(const frames of [[opponent,other],[opponent,other,opponent],[opponent,{...opponent,pieces:[]}]]){
    coach.reset();
    const sentBefore=sent.length;
    shown(read());
    for(const frame of frames)coach.scouted(frame);
    const final=read(),expected=frames.at(-1)===opponent;
    assert.match(final.scout.title,expected?/见到两星凯尔/:/没看清凯尔/);
    assert.ok(!final.b.rivals.some(Boolean));
    assert.ok(!JSON.stringify(sent.slice(sentBefore)).includes('private'));
  }
}
{
  for(const event of ['suspended','shopDirty','live','error','held','gap','layout','roundHeld','lineup']){
    coach.reset();
    shown(read());
    coach.scouted(opponent);
    if(event==='held')coach.scouted(opponent,true);
    else if(event==='gap')read({...own,match:false});
    else if(event==='layout')coach.scouted({...opponent,width:1920,height:1080});
    else if(event==='roundHeld')coach.scouted({...opponent,roundHeld:true});
    else if(event==='lineup')coach.receive('frame',{frame:{lineupPage:'checking'}});
    else coach.receive(event,null);
    assert.ok(!coach.scoutEvidence().stars.length,event);
    assert.ok(!read()?.scout,event);
  }
}
{
  coach.reset();
  const q=read();
  fields.hudEnabled.checked=false;
  shown(q);
  coach.scouted(opponent);
  fields.hudEnabled.checked=true;
  assert.ok(!read().scout);
  coach.reset();
  const fresh=read();
  shown(fresh);
  coach.scouted(opponent);
  fields.autoScout.checked=false;
  coach.clearIntel();
  assert.ok(!read().scout);
  fields.autoScout.checked=true;
  assert.ok(!read().scout);
  assert.ok(!coach.scoutEvidence().stars.length);
}
{
  coach.reset();
  shown(read());
  coach.scouted(opponent);
  assert.ok(read().scout.returned);
  fields.autoScout.checked=false;
  assert.ok(!coach.overlayPlan()?.scoutHint);
  coach.clearIntel();
  fields.autoScout.checked=true;
  assert.ok(!coach.overlayPlan()?.scoutHint,'a late refresh cannot show a cleared answer');
}
console.log('PASS • coach to HUD and back, actual display, stale receipt, hidden control and no opponent data in AI inputs');
console.log('PASS • latest opponent only, return to own board, interrupted display and disabled scouting');
