'use strict';
// Use the real selection, coach, action and timing modules. The platform is
// stubbed so no profile, timer, network or match recording is needed.
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const rounds=require('./rounds.cjs');
const core=file=>require('../ui/'+file);
const M=core('mains'),db=structuredClone(rounds.db);
const noop=()=>{},empty=()=>({units:[],shop:[],traits:{}});
const fields={autoScout:{checked:true},hudEnabled:{checked:true},fieldMarks:{checked:true},matchLog:{checked:true}};
const calls=[],sent=[],finishes=[];
db.provider='datatft';
const team=db.comps[0];
Object.assign(team,{compId:'71',kind:'guide',strategyKey:'a'.repeat(64),
  strategyGuide:{core:'后排主力',open:'有成装再考虑',early:'前期直接上人口',mid:'中期追主力',late:'后期直接刷新'}});
db.comps.push({...structuredClone(team),compId:'72',strategyKey:'b'.repeat(64),strategyGuide:{late:'另一套后期说明'}});
let fixed='71',serial=0;
const context=vm.createContext({
  db,E:core('engine'),Engine:core('engine'),Season:core('season'),Tempo:core('tempo'),Playbook:core('playbook'),
  Smeech:core('smeech'),Synergy:core('synergy'),Outlook:core('outlook'),TeamChoice:core('team-choice'),
  Timeline:{clear:noop,observe:noop,idle:noop,stale:noop,usage:noop,local:noop,begin:noop,invalidate:noop,
    waiting:noop,failure:noop,finish:s=>finishes.push(s)},Lineup:{find:id=>db.comps.find(c=>c.compId===id),release:noop},
  Journal:{interrupt:noop,track:noop,observe:noop,token:noop},Mains:{stamp:M.stamp,reset:noop,pinned:c=>c?.compId===fixed},
  Notebook:{match:()=>[],recall:()=>''},Settings:{goal:'balance'},TargetScan:{pending:false,cancel:noop},
  AIProfiles:{load:noop},Sounds:{stopSalute:noop,locked:noop},Guide:{open:noop,followTarget:noop},toast:noop,
  document:{addEventListener:noop},$:selector=>fields[selector.slice(1)],dialog:{open:false},short:s=>s,
  clearTimeout:noop,setTimeout:noop,manual:empty(),excluded:empty(),live:true,mismatch:false,source:'live',
  lastBoard:'',signal:'',heroes:Object.fromEntries(db.heroes.map(h=>[h.id,h])),items:{},auto:empty(),state:null,TextEncoder,
  native:{core:{invoke:async(method,{msg})=>{assert.equal(method,'dispatch');calls.push(msg)}}},
  send:(type,data)=>sent.push({type,data}),tab:'live',render:()=>paint(),SeasonBook:core('season-book')
});
const coach=vm.runInContext(['scout','scout-cells','coach'].map(name=>
  fs.readFileSync(require.resolve('../ui/'+name+'.js'),'utf8')).join('\n')+'\nCoach',context);
function paint(){
  if(!context.state)return;
  const b=coach.merge({...empty(),units:[...context.auto.units],shop:[...context.auto.shop]});
  const pool=M.decide(db,b,db.comps,fixed,db.comps.find(c=>c.compId===b.lock));
  coach.update(b,pool.rows);
  return coach.current();
}
function read(round='4-2',key='buy',options={}){
  const b=rounds.turn(key,{round,hp:30,gold:49,shopComplete:true,shop:['4558'],timer:16,bench:[],...options}).b;
  const frame={...b,match:true,width:2560,height:1440,pieces:b.pieces.map(([name,slot,star,x,y,confidence])=>
    ({name,slot,star,x,y,confidence}))};
  coach.advance({source:'live',serial:++serial,frame});
  context.state=context.E.stabilize(context.state,frame,Date.now());
  context.auto=context.state.board;return paint();
}
const asks=()=>calls.filter(m=>m.type==='ask');
const cancel=()=>calls.filter(m=>m.type==='cancelCoach');
const reply=request=>coach.receive('coachReply',{request:request.request,review:{action:'buy',marker:'linked'},
  text:'拿下凯尔 · 4 金\n已核验本店来牌',tools:['mark_shop'],mark:{kind:'shop',id:'4558'},calls:1});
function reset(){
  context.state=null;context.auto=empty();coach.reset();calls.length=sent.length=finishes.length=0;
}
const original=read();
assert.equal(original.context.lock,'71');
coach.select('72',false,true);
assert.equal(coach.current().context.lock,'72');
assert.equal(coach.current().context.candidates[0].id,'72');
reset();fixed='';
const auto=read();
assert.equal(auto.context.lock,'');
assert.equal(auto.context.candidates[0].id,auto.r.c.compId);
reset();fixed='71';
coach.receive('coachConfig',{profileId:'fake',enabled:true});
{
  const first=read(),request=asks()[0];
  assert.equal(request.context.lock,'71');
  assert.doesNotMatch(JSON.stringify(request),/另一套后期说明|后排主力|后期直接刷新|strategyGuide/);
  const old=team.strategyGuide.late;
  team.strategyGuide.mid='非当前阶段仅改文字';
  team.strategySync={checked:123};
  db.comps[1].strategyGuide.late='其他阵容的文字改动';
  assert.equal(paint().signature,first.signature);
  assert.equal(cancel().length,0);
  team.strategyGuide.late='同补丁后期攻略发生更新';
  db.comps=structuredClone(db.comps);
  const next=paint();
  assert.notEqual(first.signature,next.signature);
  assert.equal(first.reviewKey,next.reviewKey);
  assert.equal(cancel().length,1);
  db.comps[0].strategyGuide.late=old;
  assert.notEqual(paint().signature,first.signature);
  reply(request);
  assert.equal(finishes.length,0);
  assert.equal(coach.currentMark(),undefined);
  assert.equal(asks().length,1);
  assert.equal(sent.filter(m=>m.type==='matchOutcome').at(-1).data.status,'stale');
  read('4-3');
  assert.equal(asks().length,2,'a genuine new turn can still ask');
}
reset();
{
  read();
  reply(asks()[0]);
  assert.equal(coach.currentMark()?.id,'4558');
  assert.equal(coach.overlayPlan()?.mark?.kind,'shop');
  const count=finishes.length;
  db.comps[0].strategyGuide.core='中后期核心思路发生改动';
  paint();
  assert.equal(coach.currentMark(),undefined);
  assert.equal(coach.overlayPlan()?.mark,undefined);
  assert.equal(finishes.length,count);
  assert.equal(asks().length,1);
  assert.doesNotMatch(JSON.stringify(sent),/另一套后期说明|后排主力|同补丁后期攻略|中后期核心思路/);
}
console.log('PASS • 同补丁只撤回本阵容当前阶段的旧答复和标记，文案更新不触发付费');
reset();
{
  const invest=()=>read('2-3','early',{hp:83,gold:69,augmentIcons:[['30009']],shop:['3566']});
  assert.ok(invest().b.funds.checking);
  const bank=invest();
  assert.equal(bank.b.funds.protect,80);
  assert.equal(coach.overlayPlan().hud.pace.kind,'bank');
  assert.equal(coach.overlayPlan().hud.pace.at,80);
  assert.ok(!bank.context.timing.level&&!bank.context.timing.max&&!bank.context.buyable.length);
  assert.equal(asks().length,0);
  const active=bank.signature;
  db.comps[0].strategyGuide.core='中后期仅变核心不影响前期';
  assert.equal(paint().signature,active);
  db.comps[0].strategyGuide.open='开局仅在有装备时再升人口';
  assert.notEqual(paint().signature,active);
  assert.equal(asks().length,0);
  read('4-1','buy',{hp:61,gold:69,shop:[]});
  const hurt=read('4-2','buy',{hp:28,gold:69});
  assert.equal(hurt.route.situation.damage,33);
  assert.ok(hurt.route.situation.danger);
  assert.equal(hurt.b.funds.protect,80);
  assert.ok(!hurt.context.timing.level&&!hurt.context.timing.max&&!hurt.context.buyable.length);
  assert.ok(!core('playbook').boardMarks(db,hurt).some(m=>m.kind==='shop'));
  assert.equal(coach.overlayPlan().hud.pace.at,80);
}
reset();
{
  context.Settings.goal='safe';
  const compare=()=>read('5-2','pair',{hp:30,gold:62,shop:[],bench:rounds.sample.rounds.pair.bench});
  const first=compare();
  assert.ok(first.context.plans);
  assert.equal(asks().length,1);
  assert.ok(!asks()[0].context.marks);
  coach.receive('coachReply',{request:asks()[0].request,review:{action:'level'},
    text:'升到 9 级 · 约 12 金\n确认人口后再补牌',tools:['compare_plans'],calls:1});
  const hud=coach.overlayPlan();
  assert.equal(hud.hud.pace.fill,'5557');
  assert.equal(hud.deployCell,undefined);
  assert.equal(hud.mark,undefined);
}
console.log('PASS • 攻略与投资保护冲突、危险掉血、分支切换时复核预算与浮层权限');
